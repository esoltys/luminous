//! The outbox: whether sync is on (`sync_meta`), the clock that stamps local
//! changes, and the ops waiting in `sync_pending_ops` to be sent.

use anyhow::Result;
use luminous_sync::{DbVersion, DeviceId, Hlc, HlcClock, LocalChange, OpId, SyncOp, SyncPayload};
use rusqlite::{params, Connection, OptionalExtension};
use std::cell::Cell;
use std::marker::PhantomData;
use std::time::{SystemTime, UNIX_EPOCH};

const META_SYNC_ENABLED: &str = "sync_enabled";

const META_PAID_SYNC_ENABLED: &str = "paid_sync_enabled";

const META_ONEDRIVE_SYNC_ENABLED: &str = "onedrive_sync_enabled";

const META_DEVICE_ID: &str = "device_id";

pub(super) const META_HLC_WALL_MS: &str = "hlc_last_wall_ms";

const META_HLC_LOGICAL: &str = "hlc_last_logical";

thread_local! {
    static SUPPRESS_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// RAII guard that suppresses local sync op recording on the current thread
/// while applying remote ops (#2801) or running internal migrations/reconciles.
///
/// Not `Send`: the depth it raises belongs to one thread, so holding it across
/// an `.await` would lower another thread's (#3267).
pub struct SyncSuppressGuard(PhantomData<*const ()>);

// Stops compiling if the guard ever becomes `Send`, which would leave two
// candidates for `check`.
const _: fn() = || {
    trait NotSend<A> {
        fn check() {}
    }
    impl<T: ?Sized> NotSend<()> for T {}
    impl<T: ?Sized + Send> NotSend<u8> for T {}
    let _ = <SyncSuppressGuard as NotSend<_>>::check;
};

impl SyncSuppressGuard {
    /// Suppresses sync recording on the current thread until dropped.
    pub fn enter() -> Self {
        SUPPRESS_DEPTH.with(|d| d.set(d.get().saturating_add(1)));
        Self(PhantomData)
    }

    /// Returns `true` if sync recording is currently suppressed on this thread.
    pub fn is_suppressed() -> bool {
        SUPPRESS_DEPTH.with(|d| d.get() > 0)
    }
}

impl Drop for SyncSuppressGuard {
    fn drop(&mut self) {
        SUPPRESS_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// Returns `true` if library sync is currently enabled in `sync_meta`.
pub fn is_enabled(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM sync_meta WHERE key = ?1",
        params![META_SYNC_ENABLED],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .is_some_and(|v| v == "1")
}

/// Enables or disables library sync in `sync_meta`.
pub fn set_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    let val = if enabled { "1" } else { "0" };
    conn.execute(
        "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![META_SYNC_ENABLED, val],
    )?;
    Ok(())
}

/// Returns `true` if paid live sync is currently active on this PC.
pub fn is_paid_sync_enabled(conn: &Connection) -> bool {
    get_meta(conn, META_PAID_SYNC_ENABLED)
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

/// Enables or disables paid live sync.
pub fn set_paid_sync_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    set_transport_enabled(conn, Transport::Paid, enabled)
}

/// Returns `true` if OneDrive library sync is currently enabled.
pub fn is_onedrive_sync_enabled(conn: &Connection) -> bool {
    get_meta(conn, META_ONEDRIVE_SYNC_ENABLED)
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

/// Enables or disables OneDrive library sync.
pub fn set_onedrive_sync_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    set_transport_enabled(conn, Transport::OneDrive, enabled)
}

/// A way of carrying changes between PCs.
#[derive(Clone, Copy)]
enum Transport {
    Paid,
    OneDrive,
}

/// Turns one transport on or off. Turning one on turns the other off, so the
/// two never run together, and `sync_enabled` stays set while either is on
/// (#2825).
fn set_transport_enabled(conn: &Connection, transport: Transport, enabled: bool) -> Result<()> {
    let (own, other) = match transport {
        Transport::Paid => (META_PAID_SYNC_ENABLED, META_ONEDRIVE_SYNC_ENABLED),
        Transport::OneDrive => (META_ONEDRIVE_SYNC_ENABLED, META_PAID_SYNC_ENABLED),
    };
    in_savepoint(conn, "sync_transport", || {
        set_meta(conn, own, if enabled { "1" } else { "0" })?;
        if enabled {
            set_meta(conn, other, "0")?;
        }
        let either = enabled || get_meta(conn, other)?.is_some_and(|v| v == "1");
        set_enabled(conn, either)
    })
}

/// Returns this installation's persistent [`DeviceId`], generating and saving
/// one on first access.
pub fn device_id(conn: &Connection) -> Result<DeviceId> {
    if let Some(existing) = get_meta(conn, META_DEVICE_ID)? {
        if !existing.is_empty() {
            return Ok(DeviceId::new(existing));
        }
    }
    let generated = DeviceId::generate();
    set_meta(conn, META_DEVICE_ID, generated.as_str())?;
    Ok(generated)
}

/// The persistent clock, as last saved in `sync_meta`.
fn saved_clock(conn: &Connection) -> Result<HlcClock> {
    let dev = device_id(conn)?;
    let last_wall = get_meta(conn, META_HLC_WALL_MS)?
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let last_logical = get_meta(conn, META_HLC_LOGICAL)?
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let last =
        (last_wall > 0 || last_logical > 0).then(|| Hlc::new(last_wall, last_logical, dev.clone()));
    Ok(HlcClock::new(dev, last.as_ref()))
}

fn save_clock(conn: &Connection, hlc: &Hlc) -> Result<()> {
    set_meta(conn, META_HLC_WALL_MS, &hlc.wall_ms.to_string())?;
    set_meta(conn, META_HLC_LOGICAL, &hlc.counter.to_string())
}

/// Proof that this thread holds the database's write lock, which reading and
/// moving the saved clock needs: otherwise two threads could be handed the same
/// clock (#3142). Only [`with_clock_locked`] makes one.
struct ClockGuard<'a> {
    conn: &'a Connection,
}

impl ClockGuard<'_> {
    /// Advances the persistent HLC clock for a local event and saves it.
    fn tick(&self) -> Result<Hlc> {
        let next = saved_clock(self.conn)?.tick();
        save_clock(self.conn, &next)?;
        Ok(next)
    }

    /// Moves the saved clock past `seen`.
    fn observe(&self, seen: &Hlc) -> Result<()> {
        save_clock(self.conn, &saved_clock(self.conn)?.observe(seen))
    }
}

/// Returns `true` if sync is enabled and not suppressed on this thread.
pub fn should_record(conn: &Connection) -> bool {
    !SyncSuppressGuard::is_suppressed() && is_enabled(conn)
}

/// Records a [`LocalChange`] as a pending [`SyncOp`] in `sync_pending_ops`
/// when sync is enabled and not suppressed.
pub fn record(conn: &Connection, change: LocalChange) -> Result<()> {
    if !should_record(conn) {
        return Ok(());
    }
    let Some(payload) = SyncPayload::from_local_change(&change) else {
        return Ok(());
    };
    with_clock_locked(conn, |clock| store_pending_op(clock, payload))
}

/// Moves the saved clock past `seen`, the newest clock merged from other
/// devices, so a change recorded from now on wins over it even when this PC's
/// clock runs behind (#3142).
pub fn observe_clock(conn: &Connection, seen: &Hlc) -> Result<()> {
    with_clock_locked(conn, |clock| clock.observe(seen))
}

/// Runs `f` holding the database's write lock, so no other thread reads or moves
/// the saved clock meanwhile (#3142).
fn with_clock_locked<T>(
    conn: &Connection,
    f: impl FnOnce(&ClockGuard<'_>) -> Result<T>,
) -> Result<T> {
    in_savepoint(conn, "sync_clock", || {
        // The update writes nothing, but takes the write lock before `f` reads.
        conn.execute("UPDATE sync_meta SET value = value WHERE 0", [])?;
        f(&ClockGuard { conn })
    })
}

/// Runs `f` atomically. A savepoint, because the caller may be in a transaction.
fn in_savepoint<T>(conn: &Connection, name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    conn.execute_batch(&format!("SAVEPOINT {name}"))?;
    let result = f();
    if result.is_err() {
        conn.execute_batch(&format!("ROLLBACK TO {name}"))?;
    }
    conn.execute_batch(&format!("RELEASE {name}"))?;
    result
}

/// Stamps `payload` and adds it to `sync_pending_ops`.
fn store_pending_op(clock: &ClockGuard<'_>, payload: SyncPayload) -> Result<()> {
    let conn = clock.conn;
    let hlc = clock.tick()?;
    let op = SyncOp::new(OpId::generate(), hlc.device_id.clone(), hlc, payload)
        .with_min_writer_version(crate::db::min_writer_version(conn)?.max(0) as DbVersion);
    let payload_json = serde_json::to_string(&op.payload)?;
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    conn.execute(
        "INSERT INTO sync_pending_ops
             (op_id, device_id, hlc_wall_ms, hlc_logical, schema_version, min_writer_version,
              payload_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            op.op_id.as_str(),
            op.device_id.as_str(),
            op.hlc.wall_ms as i64,
            i64::from(op.hlc.counter),
            i64::from(op.schema_version),
            i64::from(op.min_writer_version),
            payload_json,
            now_secs,
        ],
    )?;
    Ok(())
}

/// Best-effort wrapper around [`record`] that logs failures instead of failing
/// the caller's local database write.
pub fn record_best_effort(conn: &Connection, change: LocalChange) {
    if let Err(e) = record(conn, change) {
        log::warn!("sync::record failed (local write preserved): {e}");
    }
}

/// Returns the number of queued local operations in `sync_pending_ops`.
pub fn pending_count(conn: &Connection) -> Result<usize> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM sync_pending_ops", [], |r| r.get(0))?;
    Ok(count.max(0) as usize)
}

/// Reads up to `limit` queued operations from `sync_pending_ops` in FIFO
/// (`seq ASC`) order, returning `(seq, SyncOp)` pairs.
pub fn pending_ops(conn: &Connection, limit: usize) -> Result<Vec<(i64, SyncOp)>> {
    let mut stmt = conn.prepare(
        "SELECT seq, op_id, device_id, hlc_wall_ms, hlc_logical, min_writer_version, payload_json
         FROM sync_pending_ops
         ORDER BY seq ASC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        let seq: i64 = r.get(0)?;
        let op_id: String = r.get(1)?;
        let device_id: String = r.get(2)?;
        let hlc_wall_ms: i64 = r.get(3)?;
        let hlc_logical: i64 = r.get(4)?;
        let min_writer_version: i64 = r.get(5)?;
        let payload_json: String = r.get(6)?;
        Ok((
            seq,
            op_id,
            device_id,
            hlc_wall_ms,
            hlc_logical,
            min_writer_version,
            payload_json,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let (seq, op_id, device_id, wall_ms, logical, min_writer_version, payload_json) = row?;
        let payload: SyncPayload = serde_json::from_str(&payload_json)?;
        let op = SyncOp::new(
            OpId::new(op_id),
            DeviceId::new(device_id.clone()),
            Hlc::new(
                wall_ms.max(0) as u64,
                logical.max(0) as u16,
                DeviceId::new(device_id),
            ),
            payload,
        )
        .with_min_writer_version(min_writer_version.max(0) as DbVersion);
        out.push((seq, op));
    }
    Ok(out)
}

/// Removes queued operations up to and including `up_to_seq` after they have
/// been pushed to the remote sync service.
pub fn clear_pending_through(conn: &Connection, up_to_seq: i64) -> Result<usize> {
    let deleted = conn.execute(
        "DELETE FROM sync_pending_ops WHERE seq <= ?1",
        params![up_to_seq],
    )?;
    Ok(deleted)
}

pub(crate) fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?)
}

pub(crate) fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub(crate) fn delete_meta(conn: &Connection, key: &str) -> Result<()> {
    conn.execute("DELETE FROM sync_meta WHERE key = ?1", params![key])?;
    Ok(())
}
