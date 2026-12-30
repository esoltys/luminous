import { formatDayAndTime } from "../../utils/formats";
import { invoke } from "@tauri-apps/api/core";
import { confirm } from "@tauri-apps/plugin-dialog";
import { collectionStore } from "../../stores/collection.svelte";
import { i18n } from "../../stores/i18n.svelte";
import { tasksStore } from "../../stores/tasks.svelte";
import { toastStore } from "../../stores/toast.svelte";
import type { BadgeSource, SubsonicServer, WebDavServer } from "../../types";
import { syncRemoteServer, type RemoteKind, type RemoteServer } from "../../utils/remoteSync";
import { combineWebdavPath } from "../../webdavDisplay";

export type { RemoteKind, RemoteServer };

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
      const result = await syncRemoteServer(this.kind, server);
      this.feedback = result.message;
      if (result.status === "already-running") toastStore.show(result.message, "info");
    } finally {
      this.syncingId = null;
      this.checkConnections();
    }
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
