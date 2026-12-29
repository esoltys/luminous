import { formatDayAndTime } from "../../utils/formats";
import { invoke } from "@tauri-apps/api/core";
import { confirm } from "@tauri-apps/plugin-dialog";
import { collectionStore } from "../../stores/collection.svelte";
import { i18n } from "../../stores/i18n.svelte";
import { tasksStore } from "../../stores/tasks.svelte";
import { toastStore } from "../../stores/toast.svelte";
import type { BadgeSource, SubsonicServer, SubsonicSyncStats, WebDavServer } from "../../types";
import { combineWebdavPath } from "../../webdavDisplay";

export type RemoteKind = "webdav" | "subsonic";
export type RemoteServer = WebDavServer | SubsonicServer;

// Fixed code from `remote_scheduler::SYNC_IN_PROGRESS`.
const isSyncInProgressError = (e: unknown) =>
  String((e as any)?.message ?? e) === "sync-in-progress";

/**
 * The state and actions shared by the Remote WebDAV and Media servers lists: live reachability,
 * the sync in flight, the sync feedback line, and how a row reads. One instance per kind keeps the
 * kind-specific details (command names, label format, feedback text) in here, so the page and the
 * list panel render both kinds the same way.
 */
export class RemoteSourceList {
  /** Live reachability per server id, refreshed whenever the list loads. `undefined` while the
   * check is still in flight. A network call, unlike a watched folder's `is_available` (a cheap
   * local `Path::exists()`), so it runs async per server rather than blocking the list render. */
  connected = $state<Record<number, boolean | undefined>>({});
  /** The server a sync started from this list is running for. */
  syncingId = $state<number | null>(null);
  feedback = $state<string | null>(null);
  /** The add or edit dialog, while open: `server` is `null` when adding. */
  dialog = $state<{ server: RemoteServer | null } | null>(null);

  constructor(readonly kind: RemoteKind) {}

  get servers(): RemoteServer[] {
    return this.kind === "webdav" ? collectionStore.webdavServers : collectionStore.subsonicServers;
  }

  /** Servers whose connection check failed. A check still in flight is not counted. */
  get unreachableCount(): number {
    return this.servers.filter((s) => !this.isReachable(s)).length;
  }

  get anySyncing(): boolean {
    return this.servers.some((s) => this.isSyncing(s));
  }

  isReachable(server: RemoteServer): boolean {
    return this.connected[server.id] !== false;
  }

  /** Syncing from here, reported by the backend, or running as a background task. */
  isSyncing(server: RemoteServer): boolean {
    return (
      this.syncingId === server.id ||
      server.syncStatus === "syncing" ||
      tasksStore.isTaskActive(`${this.kind}-sync-${server.id}`)
    );
  }

  async load(): Promise<void> {
    try {
      if (this.kind === "webdav") await collectionStore.refreshWebDavServers();
      else await collectionStore.refreshSubsonicServers();
      this.checkConnections();
    } catch (e) {
      console.error(`Failed to load ${this.kind} servers:`, e);
    }
  }

  checkConnections(): void {
    for (const server of this.servers) {
      this.checkConnection(server);
    }
  }

  checkConnection(server: RemoteServer): void {
    const check =
      this.kind === "webdav"
        ? invoke<boolean>("check_webdav_connection", { id: server.id })
        : invoke("check_subsonic_connection", { id: server.id }).then(() => true);
    check
      .then((ok) => {
        this.connected[server.id] = ok;
      })
      .catch(() => {
        this.connected[server.id] = false;
      });
  }

  openAdd(): void {
    this.dialog = { server: null };
  }

  openEdit(server: RemoteServer): void {
    this.dialog = { server };
  }

  closeDialog(): void {
    this.dialog = null;
  }

  dismissFeedback(): void {
    this.feedback = null;
  }

  async sync(server: RemoteServer): Promise<void> {
    if (this.isSyncing(server)) return;
    this.syncingId = server.id;
    this.feedback = null;
    try {
      if (this.kind === "webdav") await this.syncWebdav(server as WebDavServer);
      else await this.syncSubsonic(server as SubsonicServer);
    } catch (e: any) {
      if (isSyncInProgressError(e)) {
        this.feedback = i18n.t("settings.syncAlreadyRunning", { name: server.name });
        toastStore.show(this.feedback, "info");
        return;
      }
      console.error(`Failed to sync ${this.kind} server:`, e);
      this.feedback =
        this.kind === "webdav"
          ? String(e?.message || e)
          : i18n.t("settings.subsonicSyncFailed", {
              name: server.name,
              error: String(e?.message || e),
            });
    } finally {
      this.syncingId = null;
      await this.load();
    }
  }

  private async syncWebdav(server: WebDavServer): Promise<void> {
    const taskId = `webdav-sync-${server.id}`;
    tasksStore.startTask({
      id: taskId,
      label: i18n.t("tasks.syncingWebdav", { name: server.name }, `Syncing ${server.name}...`),
      contextName: server.name,
    });
    try {
      const stats = await invoke<{
        added: number;
        updated: number;
        removed: number;
        errors: number;
      }>("sync_webdav_server", { id: server.id });
      let feedback = i18n.t("settings.webdavSyncComplete", {
        added: stats.added,
        updated: stats.updated,
        errors: stats.errors,
      });
      if (stats.errors > 0) feedback += ` ${i18n.t("settings.webdavSyncErrorsHint")}`;
      this.feedback = feedback;
      tasksStore.completeTask(taskId, `${server.name}: ${feedback}`);
    } catch (e: any) {
      if (isSyncInProgressError(e)) {
        // Another sync of this server is running and owns the task row; its
        // progress events re-create it if this clear removed it.
        tasksStore.clearTask(taskId);
      } else {
        tasksStore.failTask(taskId, String(e?.message || e));
      }
      throw e;
    }
  }

  private async syncSubsonic(server: SubsonicServer): Promise<void> {
    // Task progress/completion is driven by the `subsonic-sync-progress`
    // listener in collectionStore, so auto-syncs get the same task row.
    const stats = await invoke<SubsonicSyncStats>("sync_subsonic_server", { id: server.id });
    this.feedback = `${server.name}: ${i18n.t("settings.subsonicSyncComplete", { ...stats })}`;
  }

  async remove(server: RemoteServer): Promise<void> {
    const message =
      this.kind === "webdav"
        ? i18n.t("settings.confirmRemoveWebdavServer", { name: server.name })
        : i18n.t("settings.confirmRemoveSubsonicServer", { name: server.name });
    if (!(await confirm(message))) return;
    try {
      await invoke(this.kind === "webdav" ? "delete_webdav_server" : "delete_subsonic_server", {
        id: server.id,
      });
      await this.load();
      await collectionStore.refreshLibrary();
      await collectionStore.refreshStats();
    } catch (e) {
      console.error(`Failed to delete ${this.kind} server:`, e);
    }
  }

  /** The row's address line: the WebDAV folder URL, or the media server URL and its software. */
  label(server: RemoteServer): string {
    if (this.kind === "webdav") {
      const s = server as WebDavServer;
      return combineWebdavPath(s.url, s.remotePath);
    }
    const s = server as SubsonicServer;
    const software = [s.serverType, s.serverVersion].filter(Boolean).join(" ");
    return software ? `${s.url} · ${software}` : s.url;
  }

  badge(server: RemoteServer): BadgeSource {
    const path = this.kind === "webdav" ? this.label(server) : (server as SubsonicServer).url;
    return {
      path,
      nickname: this.kind === "webdav" ? server.nickname : server.nickname || server.name,
      icon: server.icon,
      color: server.color,
      is_available: this.isReachable(server),
    };
  }

  statusText(server: RemoteServer): string {
    if (this.isSyncing(server)) return i18n.t("settings.webdavStatusSyncing");
    if (server.lastSyncedAt) {
      return i18n.t("settings.webdavStatusSynced", {
        time: formatDayAndTime(new Date(server.lastSyncedAt * 1000)),
      });
    }
    return i18n.t("settings.webdavStatusNeverSynced");
  }

  nextSyncText(server: RemoteServer): string | null {
    if (!server.autoSyncEnabled || !server.enabled || this.isSyncing(server)) return null;
    if (!server.nextAutoSyncAt) return null;
    const minutes = Math.max(1, Math.round((server.nextAutoSyncAt * 1000 - Date.now()) / 60000));
    return i18n.t("settings.webdavNextSyncIn", { minutes });
  }
}
