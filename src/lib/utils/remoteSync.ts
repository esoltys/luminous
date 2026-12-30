import { invoke } from "@tauri-apps/api/core";
import { collectionStore } from "../stores/collection.svelte";
import { i18n } from "../stores/i18n.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import type { SubsonicServer, SubsonicSyncStats, WebDavServer } from "../types";

export type RemoteKind = "webdav" | "subsonic";
export type RemoteServer = WebDavServer | SubsonicServer;

export interface RemoteSyncResult {
  status: "ok" | "already-running" | "error";
  message: string;
}

// Fixed code from `remote_scheduler::SYNC_IN_PROGRESS`.
const isSyncInProgressError = (e: unknown) =>
  String((e as { message?: unknown } | null)?.message ?? e) === "sync-in-progress";

function errorMessage(e: unknown): string {
  return String((e as { message?: unknown } | null)?.message || e);
}

/**
 * Triggers a sync for a WebDAV or Subsonic server, keeps `tasksStore` and the server list in
 * `collectionStore` in sync, and returns a localized outcome message for the caller to present.
 * Does not touch UI state or run connection probes.
 */
export async function syncRemoteServer(
  kind: RemoteKind,
  server: RemoteServer,
): Promise<RemoteSyncResult> {
  try {
    const message =
      kind === "webdav"
        ? await syncWebdav(server as WebDavServer)
        : await syncSubsonic(server as SubsonicServer);
    return { status: "ok", message };
  } catch (e: unknown) {
    if (isSyncInProgressError(e)) {
      return {
        status: "already-running",
        message: i18n.t("settings.syncAlreadyRunning", { name: server.name }),
      };
    }
    console.error(`Failed to sync ${kind} server:`, e);
    const error = errorMessage(e);
    return {
      status: "error",
      message:
        kind === "webdav"
          ? error
          : i18n.t("settings.subsonicSyncFailed", { name: server.name, error }),
    };
  } finally {
    try {
      if (kind === "webdav") await collectionStore.refreshWebDavServers();
      else await collectionStore.refreshSubsonicServers();
    } catch (e) {
      console.error(`Failed to refresh ${kind} servers after sync:`, e);
    }
  }
}

async function syncWebdav(server: WebDavServer): Promise<string> {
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
    tasksStore.completeTask(taskId, `${server.name}: ${feedback}`);
    return feedback;
  } catch (e: unknown) {
    if (isSyncInProgressError(e)) {
      // Another sync of this server is running and owns the task row; its
      // progress events re-create it if this clear removed it.
      tasksStore.clearTask(taskId);
    } else {
      tasksStore.failTask(taskId, errorMessage(e));
    }
    throw e;
  }
}

async function syncSubsonic(server: SubsonicServer): Promise<string> {
  // Task progress/completion is driven by the `subsonic-sync-progress`
  // listener in collectionStore, so auto-syncs get the same task row.
  const stats = await invoke<SubsonicSyncStats>("sync_subsonic_server", { id: server.id });
  return `${server.name}: ${i18n.t("settings.subsonicSyncComplete", { ...stats })}`;
}
