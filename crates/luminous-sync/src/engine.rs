use crate::client::{SyncClient, WireOp};
use crate::clock::{DeviceId, HlcClock};
use crate::crypto::E2eeVault;
use crate::error::SyncError;
use crate::merge::{merge, release_held_ops};
use crate::ops::{DbVersion, LocalChange, OpId, SyncOp, SyncPayload};
use crate::state::SyncedState;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex as AsyncMutex;

/// Configuration for [`SyncEngine`].
#[derive(Clone)]
pub struct SyncConfig {
    pub base_url: String,
    pub auth_token: Option<String>,
    pub device_id: DeviceId,
    pub e2ee_enabled: bool,
    pub initial_cursor: Option<String>,
    /// This build's database version: ops stamped above it are held.
    pub build: DbVersion,
    /// The local database's writer floor, stamped on every op recorded here.
    pub min_writer_version: DbVersion,
}

/// Current operational status of [`SyncEngine`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    Idle,
    Syncing,
    Offline { pending: usize },
    Locked,
    Error { message: String },
}

/// Summary returned by [`SyncEngine::sync_now`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncReport {
    pub pushed: usize,
    pub pulled: usize,
    pub applied_changes: usize,
    pub deferred_ops: usize,
    pub cursor: Option<String>,
}

/// Opaque handle returned by [`SyncEngine::subscribe`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubscriptionId(u64);

type SubscriberCallback = Arc<dyn Fn(&[LocalChange]) + Send + Sync>;

struct EngineState {
    synced: SyncedState,
    pending: VecDeque<SyncOp>,
    cursor: Option<String>,
    vault: Option<E2eeVault>,
    e2ee_enabled: bool,
    status: SyncStatus,
    subscribers: Vec<(SubscriptionId, SubscriberCallback)>,
}

/// High-level hosted sync coordinator driven by the app edge.
///
/// The app calls [`Self::record`], [`Self::sync_now`], [`Self::subscribe`],
/// and [`Self::status`] without touching operations, clocks, or wire formats.
pub struct SyncEngine {
    clock: HlcClock,
    client: SyncClient,
    inner: Mutex<EngineState>,
    sync_lock: AsyncMutex<()>,
    next_sub_id: AtomicU64,
    build: DbVersion,
    min_writer_version: DbVersion,
}

impl SyncEngine {
    /// Creates a new [`SyncEngine`] from persisted state and configuration.
    pub fn new(config: SyncConfig, initial_state: SyncedState) -> Result<Self, SyncError> {
        let client = SyncClient::new(config.base_url, config.auth_token)?;
        let initial_status = if config.e2ee_enabled {
            SyncStatus::Locked
        } else {
            SyncStatus::Idle
        };
        let last_hlc = initial_state.max_hlc();
        Ok(Self {
            clock: HlcClock::new(config.device_id, last_hlc.as_ref()),
            client,
            inner: Mutex::new(EngineState {
                synced: initial_state,
                pending: VecDeque::new(),
                cursor: config.initial_cursor,
                vault: None,
                e2ee_enabled: config.e2ee_enabled,
                status: initial_status,
                subscribers: Vec::new(),
            }),
            sync_lock: AsyncMutex::new(()),
            next_sub_id: AtomicU64::new(1),
            build: config.build,
            min_writer_version: config.min_writer_version,
        })
    }

    /// Attaches an unlocked [`E2eeVault`] (or replaces it after passphrase unlock/reset).
    pub fn set_vault(&self, vault: Option<E2eeVault>) {
        let mut guard = self.inner.lock();
        guard.e2ee_enabled = vault.is_some();
        guard.vault = vault;
        if guard.status == SyncStatus::Locked && guard.vault.is_some() {
            guard.status = if guard.pending.is_empty() {
                SyncStatus::Idle
            } else {
                SyncStatus::Offline {
                    pending: guard.pending.len(),
                }
            };
        }
    }

    /// Records a local domain change into the pending queue without blocking on the network.
    pub fn record(&self, change: LocalChange) -> Result<(), SyncError> {
        let payload = SyncPayload::from_local_change(&change).ok_or_else(|| {
            SyncError::InvalidInput("cannot record merge-output-only change".to_string())
        })?;
        let hlc = self.clock.tick();
        let op = SyncOp::new(
            OpId::generate(),
            self.clock.device_id().clone(),
            hlc,
            payload,
        )
        .with_min_writer_version(self.min_writer_version);

        let mut guard = self.inner.lock();
        let outcome = merge(&guard.synced, std::slice::from_ref(&op), self.build);
        guard.synced = outcome.state;
        guard.pending.push_back(op);
        let pending_len = guard.pending.len();
        if let SyncStatus::Offline { pending } = &mut guard.status {
            *pending = pending_len;
        }
        Ok(())
    }

    /// Pushes queued local ops and pulls remote ops, merging and notifying subscribers.
    ///
    /// On network failure, queued ops are preserved in order for the next retry.
    pub async fn sync_now(&self) -> Result<SyncReport, SyncError> {
        let _sync_guard = self.sync_lock.lock().await;

        let (device_id, pending_snapshot, vault, initial_cursor) = {
            let mut guard = self.inner.lock();
            if guard.e2ee_enabled && guard.vault.is_none() {
                guard.status = SyncStatus::Locked;
                return Err(SyncError::Locked);
            }
            guard.status = SyncStatus::Syncing;
            (
                self.clock.device_id().clone(),
                guard.pending.iter().cloned().collect::<Vec<_>>(),
                guard.vault.clone(),
                guard.cursor.clone(),
            )
        };

        // 1. Push pending ops (idempotent by op_id).
        let wire_ops: Vec<WireOp> = match &vault {
            Some(v) => pending_snapshot
                .iter()
                .map(|op| v.encrypt_op(op).map(|e| WireOp::Encrypted { op: e }))
                .collect::<Result<Vec<_>, _>>()?,
            None => pending_snapshot
                .iter()
                .map(|op| WireOp::Plain {
                    op: Box::new(op.clone()),
                })
                .collect(),
        };

        let pushed = wire_ops.len();
        if let Err(err) = self.client.push(&device_id, &wire_ops).await {
            self.record_sync_failure(&err);
            return Err(err);
        }

        // Remove pushed ops from the front of the queue (keeping any recorded mid-sync).
        {
            let mut guard = self.inner.lock();
            for _ in 0..pushed {
                guard.pending.pop_front();
            }
        }

        // 2. Pull remote ops until caught up.
        let mut cursor = initial_cursor;
        let mut pulled_ops = Vec::new();
        loop {
            let page = match self.client.pull(cursor.as_deref()).await {
                Ok(p) => p,
                Err(err) => {
                    self.record_sync_failure(&err);
                    return Err(err);
                }
            };

            for w in page.ops {
                let op = match (w, &vault) {
                    (WireOp::Plain { op }, _) => *op,
                    (WireOp::Encrypted { op }, Some(v)) => v.decrypt_op(&op)?,
                    (WireOp::Encrypted { .. }, None) => {
                        let mut guard = self.inner.lock();
                        guard.status = SyncStatus::Locked;
                        return Err(SyncError::Locked);
                    }
                };
                self.clock.observe(&op.hlc);
                pulled_ops.push(op);
            }

            if let Some(next) = page.next_cursor {
                cursor = Some(next);
            }
            if !page.has_more {
                break;
            }
        }

        let pulled = pulled_ops.len();
        let (changes, deferred_ops, subscribers) = {
            let mut guard = self.inner.lock();
            let released = release_held_ops(&guard.synced, self.build);
            let mut outcome = merge(&released.state, &pulled_ops, self.build);
            outcome.changes.splice(0..0, released.changes);
            guard.synced = outcome.state;
            guard.cursor = cursor.clone();
            guard.status = if guard.pending.is_empty() {
                SyncStatus::Idle
            } else {
                SyncStatus::Offline {
                    pending: guard.pending.len(),
                }
            };
            let subs: Vec<SubscriberCallback> =
                guard.subscribers.iter().map(|(_, cb)| cb.clone()).collect();
            (outcome.changes, outcome.deferred_count, subs)
        };

        if !changes.is_empty() {
            for cb in subscribers {
                cb(&changes);
            }
        }

        Ok(SyncReport {
            pushed,
            pulled,
            applied_changes: changes.len(),
            deferred_ops,
            cursor,
        })
    }

    fn record_sync_failure(&self, err: &SyncError) {
        let mut guard = self.inner.lock();
        guard.status = match err {
            SyncError::Network(_) => SyncStatus::Offline {
                pending: guard.pending.len(),
            },
            SyncError::Locked => SyncStatus::Locked,
            other => SyncStatus::Error {
                message: other.to_string(),
            },
        };
    }

    /// Registers a callback invoked whenever remote changes are merged.
    pub fn subscribe(
        &self,
        callback: impl Fn(&[LocalChange]) + Send + Sync + 'static,
    ) -> SubscriptionId {
        let id = SubscriptionId(self.next_sub_id.fetch_add(1, Ordering::Relaxed));
        self.inner.lock().subscribers.push((id, Arc::new(callback)));
        id
    }

    /// Removes a previously registered subscriber.
    pub fn unsubscribe(&self, id: SubscriptionId) {
        self.inner
            .lock()
            .subscribers
            .retain(|(sub_id, _)| *sub_id != id);
    }

    /// Returns the current [`SyncStatus`].
    pub fn status(&self) -> SyncStatus {
        self.inner.lock().status.clone()
    }

    /// Returns a snapshot of the current [`SyncedState`].
    pub fn state_snapshot(&self) -> SyncedState {
        self.inner.lock().synced.clone()
    }

    /// Returns the number of queued local operations awaiting push.
    pub fn pending_count(&self) -> usize {
        self.inner.lock().pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::PushRequest;
    use crate::clock::Hlc;
    use std::collections::HashSet;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    struct DedupPushResponder {
        seen: Arc<Mutex<HashSet<String>>>,
    }

    impl Respond for DedupPushResponder {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let body: PushRequest = serde_json::from_slice(&request.body).expect("valid push json");
            let mut guard = self.seen.lock();
            let mut accepted = 0usize;
            let mut duplicate = 0usize;
            for op in body.ops {
                if guard.insert(op.op_id().0.clone()) {
                    accepted += 1;
                } else {
                    duplicate += 1;
                }
            }
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accepted": accepted,
                "duplicate": duplicate,
            }))
        }
    }

    #[tokio::test]
    async fn offline_queueing_resumes_after_dropped_connection_without_duplicates() {
        let server = MockServer::start().await;
        let seen_ids = Arc::new(Mutex::new(HashSet::new()));

        let config = SyncConfig {
            base_url: server.uri(),
            auth_token: Some("tok-1".to_string()),
            device_id: DeviceId::new("dev-a"),
            e2ee_enabled: false,
            initial_cursor: None,
            build: 123,
            min_writer_version: 0,
        };
        let engine = SyncEngine::new(config, SyncedState::default()).expect("engine");

        // Record two changes while offline (no mock mounted yet -> connection/404 failure).
        engine
            .record(LocalChange::SetSongRating {
                sync_key: "aud:1".to_string(),
                rating: Some(5),
            })
            .expect("record 1");
        engine
            .record(LocalChange::AddPlays {
                sync_key: "aud:1".to_string(),
                delta: 1,
            })
            .expect("record 2");
        assert_eq!(engine.pending_count(), 2);

        // Simulate dropped/503 server on first sync attempt.
        let fail_guard = Mock::given(method("POST"))
            .and(path("/v1/ops/push"))
            .respond_with(ResponseTemplate::new(503))
            .mount_as_scoped(&server)
            .await;

        let err = engine.sync_now().await.expect_err("503 should fail");
        assert!(matches!(err, SyncError::Network(_)));
        assert_eq!(engine.status(), SyncStatus::Offline { pending: 2 });
        assert_eq!(engine.pending_count(), 2);
        drop(fail_guard);

        // Server recovers: mount dedup push + pull.
        Mock::given(method("POST"))
            .and(path("/v1/ops/push"))
            .respond_with(DedupPushResponder {
                seen: seen_ids.clone(),
            })
            .mount(&server)
            .await;

        let remote_op = SyncOp::new(
            OpId::new("remote-1"),
            DeviceId::new("dev-b"),
            Hlc::new(9_000, 0, DeviceId::new("dev-b")),
            SyncPayload::AddPlays {
                sync_key: "aud:1".to_string(),
                delta: 4,
            },
        );
        Mock::given(method("GET"))
            .and(path("/v1/ops/pull"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "ops": [{ "mode": "plain", "op": remote_op }],
                "next_cursor": "c-1",
                "has_more": false
            })))
            .mount(&server)
            .await;

        let received = Arc::new(Mutex::new(Vec::<LocalChange>::new()));
        let received_clone = received.clone();
        engine.subscribe(move |changes| {
            received_clone.lock().extend_from_slice(changes);
        });

        let report = engine.sync_now().await.expect("resume succeeds");
        assert_eq!(report.pushed, 2);
        assert_eq!(report.pulled, 1);
        assert_eq!(engine.pending_count(), 0);
        assert_eq!(engine.status(), SyncStatus::Idle);
        assert_eq!(engine.state_snapshot().total_plays("aud:1"), 5);
        assert_eq!(received.lock().len(), 1);
        assert_eq!(seen_ids.lock().len(), 2);
    }

    #[tokio::test]
    async fn retried_client_push_does_not_duplicate_on_server() {
        let server = MockServer::start().await;
        let seen_ids = Arc::new(Mutex::new(HashSet::new()));

        Mock::given(method("POST"))
            .and(path("/v1/ops/push"))
            .respond_with(DedupPushResponder {
                seen: seen_ids.clone(),
            })
            .mount(&server)
            .await;

        let client = SyncClient::new(server.uri(), None).expect("client");
        let dev = DeviceId::new("dev-a");
        let op = SyncOp::new(
            OpId::new("idempotent-op-1"),
            dev.clone(),
            Hlc::new(1000, 0, dev.clone()),
            SyncPayload::SetLyricOffset {
                sync_key: "aud:1".to_string(),
                offset_ms: 250,
            },
        );
        let batch = vec![WireOp::Plain { op: Box::new(op) }];

        let first = client.push(&dev, &batch).await.expect("first push");
        let second = client.push(&dev, &batch).await.expect("retry push");

        assert_eq!(first.accepted, 1);
        assert_eq!(first.duplicate, 0);
        assert_eq!(second.accepted, 0);
        assert_eq!(second.duplicate, 1);
        assert_eq!(seen_ids.lock().len(), 1);
    }
}
