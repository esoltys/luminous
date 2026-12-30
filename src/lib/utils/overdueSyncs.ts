/**
 * Offers to sync sources whose automatic sync hasn't run in a while (#3293). The server
 * auto-syncs only fire after a whole interval of the app staying open, and the OneDrive
 * ones can't run while signed out, so either can fall behind without anything failing.
 */
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { syncRemoteServer } from "./remoteSync";
import { collectionStore } from "../stores/collection.svelte";
import { i18n } from "../stores/i18n.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { onedriveStore } from "../stores/onedrive.svelte";
import { onedriveMusicStore } from "../stores/onedriveMusic.svelte";
import { prefs } from "../stores/prefs.svelte";
import { radioStore } from "../stores/radio.svelte";
import { toastStore } from "../stores/toast.svelte";
import type { RadioDirectoryStatus, SubsonicServer, WebDavServer } from "../types";

/** Long enough after launch for the syncs that catch up by themselves to have done so. */
const CHECK_DELAY_MS = 3 * 60 * 1000;
const DAY_S = 24 * 60 * 60;
/** A source is overdue after this, or after two of its own intervals if that is longer. */
const MIN_OVERDUE_S = 2 * DAY_S;
/** A source whose offer the user closed or took up isn't offered again for this long. */
const QUIET_S = 3 * DAY_S;
const SETTING_KEY = "overdue_sync_answered";

/** Why a source can't sync until the user does something. */
type Blocker = "signIn" | "permission";

export interface SyncSource {
  /** Stable across launches, e.g. `webdav-2`. */
  id: string;
  name: string;
  /** Unix seconds of the last successful run; `null` leaves the source out. */
  lastSyncedAt: number | null | undefined;
  intervalS?: number;
  blocker?: Blocker;
  /** Where to fix `blocker`. */
  openSettings?: () => void;
  run: () => Promise<void>;
}

export function isOverdue(source: SyncSource, nowS: number): boolean {
  if (!source.lastSyncedAt) return false;
  return nowS - source.lastSyncedAt > Math.max(MIN_OVERDUE_S, 2 * (source.intervalS ?? 0));
}

function serverSources(
  kind: "webdav" | "subsonic",
  servers: (WebDavServer | SubsonicServer)[],
): SyncSource[] {
  return servers
    .filter((s) => s.enabled && s.autoSyncEnabled && s.syncStatus !== "syncing")
    .map((server) => ({
      id: `${kind}-${server.id}`,
      name: server.nickname || server.name,
      // A server that has never synced is measured from when it was added.
      lastSyncedAt: server.lastSyncedAt ?? server.createdAt,
      intervalS: server.syncIntervalMinutes * 60,
      run: async () => {
        const result = await syncRemoteServer(kind, server);
        if (result.status === "already-running") toastStore.show(result.message, "info");
        else if (result.status === "error") reportFailure(result.message);
      },
    }));
}

async function radioSources(): Promise<SyncSource[]> {
  const status = await invoke<RadioDirectoryStatus | null>("get_radio_directory_status");
  if (!status?.optedIn || status.syncInProgress) return [];
  return [
    {
      id: "radio",
      name: i18n.t("overdueSync.radioDirectory"),
      lastSyncedAt: status.lastSyncedAt,
      run: async () => {
        await radioStore.init();
        await radioStore.syncDirectory();
      },
    },
  ];
}

/** OneDrive's manual syncs record a failure without raising it, so say so here. */
function reportFailure(message: string | null) {
  if (message) toastStore.error(message);
}

async function oneDriveSources(): Promise<SyncSource[]> {
  await Promise.all([onedriveStore.init(), onedriveMusicStore.load()]);
  const blocked = (scope: string): Blocker | undefined => {
    if (!onedriveStore.signedIn) return "signIn";
    const granted = onedriveStore.grantedScopes.some(
      (s) => s.toLowerCase() === scope.toLowerCase(),
    );
    return granted ? undefined : "permission";
  };
  const appFolder = {
    blocker: blocked("Files.ReadWrite.AppFolder"),
    openSettings: () => onedriveStore.openPanel(),
  };
  const sources: SyncSource[] = [];
  if (onedriveStore.syncEnabled && !onedriveStore.paidSyncActive && !onedriveStore.syncing) {
    sources.push({
      id: "onedrive-sync",
      name: i18n.t("overdueSync.onedriveLibrary"),
      lastSyncedAt: onedriveStore.lastSyncAtEpoch,
      ...appFolder,
      run: () => onedriveStore.syncNow(),
    });
  }
  const scans = onedriveMusicStore.folders.flatMap((f) => f.lastSyncedAt ?? []);
  if (scans.length > 0 && !onedriveMusicStore.syncing) {
    sources.push({
      id: "onedrive-music",
      name: i18n.t("overdueSync.onedriveMusic"),
      lastSyncedAt: Math.min(...scans),
      blocker: blocked("Files.Read"),
      openSettings: () => navigationStore.openSettings("sources"),
      run: async () => {
        await onedriveMusicStore.syncNow();
        reportFailure(onedriveMusicStore.error);
      },
    });
  }
  if (onedriveStore.backupEnabled && !onedriveStore.backupBusy) {
    sources.push({
      id: "onedrive-backup",
      name: i18n.t("overdueSync.onedriveBackup"),
      lastSyncedAt: onedriveStore.lastBackupAtEpoch,
      ...appFolder,
      run: async () => {
        await onedriveStore.backupNow();
        reportFailure(onedriveStore.backupError);
      },
    });
  }
  return sources;
}

/** Every automatic sync that is switched on and not running right now. */
async function collectSources(): Promise<SyncSource[]> {
  const groups = await Promise.allSettled([
    collectionStore
      .refreshWebDavServers()
      .then(() => serverSources("webdav", collectionStore.webdavServers)),
    collectionStore
      .refreshSubsonicServers()
      .then(() => serverSources("subsonic", collectionStore.subsonicServers)),
    radioSources(),
    oneDriveSources(),
  ]);
  return groups.flatMap((g) => (g.status === "fulfilled" ? (g.value ?? []) : []));
}

function parseAnswered(value: string | undefined): Record<string, number> {
  try {
    return JSON.parse(value ?? "{}") ?? {};
  } catch {
    return {};
  }
}

/**
 * Resolves once the window is on screen, so a notification that closes itself isn't spent
 * while the app is minimized or in the tray. Restoring the window focuses it.
 */
async function windowShown(): Promise<void> {
  const appWindow = getCurrentWindow();
  const shown = async () => !(await appWindow.isMinimized()) && (await appWindow.isVisible());
  if (await shown()) return;
  await new Promise<void>((resolve, reject) => {
    const listening = appWindow.onFocusChanged(async ({ payload: focused }) => {
      if (!focused || !(await shown())) return;
      resolve();
      (await listening)();
    });
    listening.catch(reject);
  });
}

/** Raises one notification for everything overdue, if anything is. */
export async function offerOverdueSyncs(nowS = Math.floor(Date.now() / 1000)): Promise<void> {
  await windowShown();
  // Offline is the user's choice or out of their hands; either way there's nothing to offer.
  if (!prefs.onlineEnabled || !navigator.onLine) return;
  const settings = await invoke<Record<string, string> | null>("get_all_app_settings");
  const answered = parseAnswered(settings?.[SETTING_KEY]);
  const due = (await collectSources()).filter(
    (s) => isOverdue(s, nowS) && !(nowS - (answered[s.id] ?? 0) < QUIET_S),
  );
  if (due.length === 0) return;

  const list = new Intl.ListFormat(i18n.currentLocale, { type: "conjunction" });
  const names = (sources: SyncSource[]) => list.format(sources.map((s) => s.name));
  const ready = due.filter((s) => !s.blocker);
  const lines = [i18n.t("overdueSync.message", { names: names(due) })];
  for (const blocker of ["signIn", "permission"] as const) {
    const held = due.filter((s) => s.blocker === blocker);
    if (held.length === 0) continue;
    const key = blocker === "signIn" ? "overdueSync.signIn" : "overdueSync.permission";
    lines.push(i18n.t(key, { names: names(held) }));
  }

  // Only an answer starts the quiet period: one that timed out unseen, or was turned off,
  // is offered again at the next launch.
  const remember = () => {
    const at = Math.floor(Date.now() / 1000);
    for (const source of due) answered[source.id] = at;
    invoke("set_app_setting", { key: SETTING_KEY, value: JSON.stringify(answered) }).catch((err) =>
      console.error("Failed to save the overdue sync answer:", err),
    );
  };
  const toastId = toastStore.channel("devices").show(
    lines.join(" "),
    "info",
    0,
    undefined,
    {
      label: i18n.t(ready.length > 0 ? "overdueSync.syncNow" : "overdueSync.openSettings"),
      icon: ready.length > 0 ? "refresh" : undefined,
      onClick: () => {
        remember();
        toastStore.dismiss(toastId);
        if (ready.length === 0) due[0].openSettings?.();
        else void Promise.allSettled(ready.map((s) => s.run()));
      },
    },
    remember,
  );
}

/** Checks once, a while after launch. Returns the function that cancels the check. */
export function scheduleOverdueSyncCheck(): () => void {
  const timer = setTimeout(() => {
    offerOverdueSyncs().catch((err) => console.error("Failed to check for overdue syncs:", err));
  }, CHECK_DELAY_MS);
  return () => clearTimeout(timer);
}
