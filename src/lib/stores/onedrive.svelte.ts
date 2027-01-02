import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { relaunch } from "@tauri-apps/plugin-process";
import { collectionStore } from "./collection.svelte";
import { i18n } from "./i18n.svelte";
import { navigationStore } from "./navigation.svelte";
import { prefs } from "./prefs.svelte";
import { tasksStore } from "./tasks.svelte";
import { toastStore, type ToastAction } from "./toast.svelte";
import { formatCommandError } from "../utils/frontendError";
import { failTaskWithError, userError } from "../utils/actionError";
import { firstRunSkipped } from "../utils/firstRunSkipped";
import type { SyncedFolderSuggestion } from "../types";

export interface ServerNeedingPassword {
  id: number;
  kind: "webdav" | "subsonic";
  name: string;
  url: string;
  username: string | null;
}

export interface SyncSetupSummary {
  hasOtherDeviceData: boolean;
  playlistsCount: number;
  stationsCount: number;
  pinsCount: number;
  suggestedFolders: SyncedFolderSuggestion[];
  serversNeedingPassword: ServerNeedingPassword[];
  waitingSongsCount: number;
  walkthroughDismissed: boolean;
}

interface OneDriveAccountStatus {
  signedIn: boolean;
  displayName: string | null;
  email: string | null;
  grantedScopes: string[];
  clientConfigured: boolean;
}

interface OneDriveBackupStatus {
  enabled: boolean;
  busy: boolean;
  lastBackupAtEpoch: number | null;
  lastBackupSizeBytes: number | null;
  lastError: string | null;
  retentionCount: number;
  machineNickname: string | null;
}

interface OneDriveSyncStatus {
  enabled: boolean;
  syncing: boolean;
  showNotification?: boolean;
  paidSyncActive: boolean;
  lastSyncAtEpoch: number | null;
  lastError: string | null;
  pendingOpsCount: number;
  remoteBytesUsed: number;
}

export interface BackupSnapshotInfo {
  itemId: string;
  fileName: string;
  sizeBytes: number;
  createdAtEpoch: number | null;
  createdAtIso: string | null;
  appVersion: string | null;
  schemaVersion: number | null;
  compatible: boolean;
  machineName?: string | null;
}

interface RestoreSuggestions {
  folders: string[];
  missingFolders?: string[];
  defaultLibraryPath?: string | null;
  audioOutputBackend: string | null;
  audioOutputDeviceId: string | null;
  sourceAppVersion: string;
  sourceCreatedAtIso: string;
  sourceMachineName?: string | null;
}

interface BackupProgress {
  phase: "snapshot" | "uploading";
  uploadedBytes: number;
  totalBytes: number;
}

interface RestoreProgress {
  phase: "downloading" | "verifying";
  downloadedBytes: number;
  totalBytes: number;
}

type BackupAction = "backup" | "list" | "restore" | "settings";

/** Whether `err` is a OneDrive failure that only signing in again fixes. */
export function isSignInError(err: unknown): boolean {
  return userError(err)?.code === "oneDriveSessionExpired";
}

class OneDriveStore {
  signedIn = $state(false);
  /** False until the backend has answered, so nothing claims "signed out" before then. */
  statusKnown = $state(false);
  displayName = $state<string | null>(null);
  email = $state<string | null>(null);
  grantedScopes = $state<string[]>([]);
  clientConfigured = $state(false);
  busy = $state(false);
  awaitingBrowserAuth = $state(false);
  error = $state<string | null>(null);

  backupEnabled = $state(false);
  backupBusy = $state(false);
  backupProgress = $state<BackupProgress | null>(null);
  lastBackupAtEpoch = $state<number | null>(null);
  lastBackupSizeBytes = $state<number | null>(null);
  backupError = $state<string | null>(null);
  /** What `backupError` came from. */
  backupFailed = $state<BackupAction>("backup");
  retentionCount = $state(7);
  machineNickname = $state<string | null>(null);

  syncEnabled = $state(false);
  syncing = $state(false);
  paidSyncActive = $state(false);
  private syncTaskActive = false;
  lastSyncAtEpoch = $state<number | null>(null);
  syncError = $state<string | null>(null);
  pendingOpsCount = $state(0);
  remoteBytesUsed = $state(0);

  syncSetupSummary = $state<SyncSetupSummary | null>(null);
  showSyncWalkthrough = $state(false);
  private awaitingInitialSyncWalkthrough = false;

  snapshots = $state<BackupSnapshotInfo[]>([]);
  loadingSnapshots = $state(false);
  restoringId = $state<string | null>(null);
  restoreProgress = $state<RestoreProgress | null>(null);
  restoreReady = $state(false);
  pendingSuggestions = $state<RestoreSuggestions | null>(null);
  panelOpenRequested = $state(false);

  private initialized = false;
  private unlisten: UnlistenFn | null = null;
  private unlistenBackup: UnlistenFn | null = null;
  private unlistenProgress: UnlistenFn | null = null;
  private unlistenRestoreProgress: UnlistenFn | null = null;
  private unlistenBrowserAuth: UnlistenFn | null = null;
  private unlistenSync: UnlistenFn | null = null;
  private unlistenAuthExpired: UnlistenFn | null = null;
  private authExpired = false;
  private _authExpiredToastId: number | null = null;

  openPanel(): void {
    this.panelOpenRequested = true;
    navigationStore.openSettings("integrations");
  }

  private sessionExpiredMessage(): string {
    return i18n.t(
      "onedrive.sessionExpiredToast",
      {},
      "Your Microsoft session expired. Please sign in again.",
    );
  }

  private sessionExpiredAction(dismiss: () => void): ToastAction {
    return {
      label: i18n.t("onedrive.signInAction", {}, "Sign in…"),
      onClick: () => {
        dismiss();
        this._authExpiredToastId = null;
        this.openPanel();
      },
    };
  }

  private applyStatus(status: OneDriveAccountStatus | null | undefined) {
    if (!status) return;
    this.statusKnown = true;
    this.signedIn = status.signedIn;
    this.displayName = status.displayName;
    this.email = status.email;
    this.grantedScopes = status.grantedScopes;
    this.clientConfigured = status.clientConfigured;
    if (status.signedIn) {
      this.error = null;
      this.syncError = null;
      this.authExpired = false;
      if (this._authExpiredToastId !== null) {
        toastStore.dismiss(this._authExpiredToastId);
        this._authExpiredToastId = null;
      }
    }
  }

  private applyBackupStatus(status: OneDriveBackupStatus | null | undefined) {
    if (!status) return;
    this.backupEnabled = status.enabled;
    this.backupBusy = status.busy;
    this.lastBackupAtEpoch = status.lastBackupAtEpoch;
    this.lastBackupSizeBytes = status.lastBackupSizeBytes;
    this.backupError = status.lastError;
    this.backupFailed = "backup";
    this.retentionCount = status.retentionCount;
    this.machineNickname = status.machineNickname ?? null;
  }

  private reconcileSyncTask(syncing: boolean, error: string | null, showNotification = false) {
    if (syncing) {
      if (showNotification && !this.syncTaskActive) {
        this.syncTaskActive = true;
        tasksStore.startTask({
          id: "onedrive-sync",
          label: i18n.t("onedrive.syncTaskLabel", {}, "Syncing library with OneDrive…"),
        });
      }
      return;
    }
    if (!this.syncTaskActive) return;
    this.syncTaskActive = false;
    if (error) {
      if (this.authExpired || isSignInError(error)) {
        tasksStore.failTask(
          "onedrive-sync",
          this.sessionExpiredMessage(),
          this.sessionExpiredAction(() => toastStore.dismissTask("onedrive-sync")),
        );
      } else {
        failTaskWithError("onedrive-sync", i18n.t("onedrive.syncFailed"), error);
      }
    } else {
      tasksStore.completeTask(
        "onedrive-sync",
        i18n.t("onedrive.syncTaskDone", {}, "OneDrive library sync complete"),
      );
      if (this.awaitingInitialSyncWalkthrough) {
        this.awaitingInitialSyncWalkthrough = false;
        void this.maybeOpenSyncWalkthrough();
      } else if (this.showSyncWalkthrough) {
        void this.refreshSyncSetupSummary();
      }
    }
  }

  private async maybeOpenSyncWalkthrough(): Promise<void> {
    if (await firstRunSkipped()) return;
    const summary = await this.refreshSyncSetupSummary();
    if (summary && summary.hasOtherDeviceData && !summary.walkthroughDismissed) {
      this.showSyncWalkthrough = true;
    }
  }

  async refreshSyncSetupSummary(): Promise<SyncSetupSummary | null> {
    try {
      const summary = await invoke<SyncSetupSummary>("onedrive_sync_setup_summary");
      this.syncSetupSummary = summary;
      return summary;
    } catch (e) {
      console.error("Failed to load sync setup summary:", e);
      return null;
    }
  }

  openSyncWalkthrough(): void {
    this.showSyncWalkthrough = true;
    void this.refreshSyncSetupSummary();
  }

  async dismissSyncWalkthrough(): Promise<void> {
    this.showSyncWalkthrough = false;
    if (this.syncSetupSummary) {
      this.syncSetupSummary = { ...this.syncSetupSummary, walkthroughDismissed: true };
    }
    try {
      await invoke("onedrive_set_sync_walkthrough_dismissed", { dismissed: true });
    } catch {
      // Fire-and-forget persistence; backend logs failures.
    }
  }

  private handleAuthExpired(): void {
    this.authExpired = true;
    // A running sync task reports the expiry itself when it fails.
    if (!this.syncTaskActive) this.showSignInNeeded();
  }

  /**
   * Says a Microsoft sign-in is needed, with a way to it. One notification however many
   * things ask; signing in dismisses it.
   */
  showSignInNeeded(): void {
    const hasVisibleToast =
      this._authExpiredToastId !== null &&
      toastStore.messages.some((m) => m.id === this._authExpiredToastId);
    if (hasVisibleToast) return;
    const toastId = toastStore.show(
      this.sessionExpiredMessage(),
      "warning",
      undefined,
      undefined,
      this.sessionExpiredAction(() => toastStore.dismiss(toastId)),
    );
    this._authExpiredToastId = toastId;
  }

  private applySyncStatus(status: OneDriveSyncStatus | null | undefined) {
    if (!status) return;
    this.syncEnabled = status.enabled;
    this.syncing = status.syncing;
    this.paidSyncActive = status.paidSyncActive;
    this.lastSyncAtEpoch = status.lastSyncAtEpoch;
    this.syncError = status.lastError;
    this.pendingOpsCount = status.pendingOpsCount;
    this.remoteBytesUsed = status.remoteBytesUsed;
    this.reconcileSyncTask(status.syncing, status.lastError, Boolean(status.showNotification));
  }

  async init(): Promise<void> {
    if (!this.initialized) {
      this.initialized = true;
      try {
        this.unlisten = await listen<OneDriveAccountStatus>("onedrive-state-changed", (event) => {
          this.applyStatus(event.payload);
        });
        this.unlistenBackup = await listen<OneDriveBackupStatus>(
          "onedrive-backup-state-changed",
          (event) => {
            this.applyBackupStatus(event.payload);
          },
        );
        this.unlistenProgress = await listen<BackupProgress | null>(
          "onedrive-backup-progress",
          (event) => {
            this.backupProgress = event.payload;
          },
        );
        this.unlistenRestoreProgress = await listen<RestoreProgress | null>(
          "onedrive-restore-progress",
          (event) => {
            this.restoreProgress = event.payload;
          },
        );
        this.unlistenBrowserAuth = await listen<boolean>(
          "onedrive-auth-browser-waiting",
          (event) => {
            this.awaitingBrowserAuth = Boolean(event.payload);
          },
        );
        this.unlistenSync = await listen<OneDriveSyncStatus>("onedrive-sync-updated", (event) => {
          this.applySyncStatus(event.payload);
        });
        this.unlistenAuthExpired = await listen("onedrive-auth-expired", () => {
          this.handleAuthExpired();
        });
      } catch {
        // Event listener unavailable in non-Tauri test environments
      }
    }
    try {
      const status = await invoke<OneDriveAccountStatus>("onedrive_status");
      this.applyStatus(status);
    } catch (e) {
      console.error("Failed to load OneDrive status:", e);
    }
    try {
      const backupStatus = await invoke<OneDriveBackupStatus>("onedrive_backup_status");
      this.applyBackupStatus(backupStatus);
    } catch {
      // Optional in tests
    }
    try {
      const syncStatus = await invoke<OneDriveSyncStatus>("onedrive_sync_status");
      this.applySyncStatus(syncStatus);
    } catch {
      // Optional in tests
    }
    try {
      const suggestions = await invoke<RestoreSuggestions | null>(
        "onedrive_get_restore_suggestions",
      );
      if (
        suggestions &&
        (suggestions.folders.length > 0 ||
          suggestions.audioOutputBackend ||
          suggestions.audioOutputDeviceId)
      ) {
        this.pendingSuggestions = suggestions;
      } else {
        this.pendingSuggestions = null;
      }
    } catch {
      // Optional in tests
    }
  }

  private failBackup(action: BackupAction, e: unknown) {
    this.backupFailed = action;
    this.backupError = formatCommandError(e);
  }

  private async runCommand(cmd: string): Promise<void> {
    this.error = null;
    try {
      const status = await invoke<OneDriveAccountStatus>(cmd);
      this.applyStatus(status);
    } catch (e) {
      this.error = formatCommandError(e);
    }
  }

  async signIn(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      await this.runCommand("onedrive_sign_in");
    } finally {
      this.busy = false;
    }
  }

  async signOut(): Promise<void> {
    await this.runCommand("onedrive_sign_out");
  }

  async setMachineNickname(nickname: string): Promise<void> {
    this.backupError = null;
    try {
      const status = await invoke<OneDriveBackupStatus>("onedrive_set_machine_nickname", {
        nickname,
      });
      this.applyBackupStatus(status);
    } catch (e) {
      this.failBackup("settings", e);
    }
  }

  async setBackupEnabled(enabled: boolean): Promise<void> {
    if (this.backupBusy) return;
    this.backupError = null;
    try {
      const status = await invoke<OneDriveBackupStatus>("onedrive_set_backup_enabled", {
        enabled,
      });
      this.applyBackupStatus(status);
      if (enabled && status.enabled) {
        prefs.backgroundSyncKeyHashing = true;
      }
    } catch (e) {
      this.failBackup("settings", e);
    }
  }

  async setSyncEnabled(enabled: boolean): Promise<void> {
    if (this.syncing) return;
    this.syncError = null;
    try {
      const status = await invoke<OneDriveSyncStatus>("onedrive_set_sync_enabled", {
        enabled,
      });
      this.applySyncStatus(status);
      if (enabled && status.enabled) {
        prefs.backgroundSyncKeyHashing = true;
        this.awaitingInitialSyncWalkthrough = true;
      } else {
        this.awaitingInitialSyncWalkthrough = false;
      }
    } catch (e) {
      this.syncError = formatCommandError(e);
    }
  }

  async syncNow(): Promise<void> {
    if (this.syncing) return;
    this.syncError = null;
    this.syncing = true;
    this.reconcileSyncTask(true, null, true);
    try {
      const status = await invoke<OneDriveSyncStatus>("onedrive_sync_now");
      this.applySyncStatus(status);
    } catch (e) {
      this.syncError = formatCommandError(e);
    } finally {
      this.syncing = false;
      this.reconcileSyncTask(false, this.syncError);
    }
  }

  async backupNow(): Promise<void> {
    if (this.backupBusy) return;
    this.backupBusy = true;
    this.backupProgress = { phase: "snapshot", uploadedBytes: 0, totalBytes: 0 };
    this.backupError = null;
    try {
      const status = await invoke<OneDriveBackupStatus>("onedrive_backup_now");
      this.applyBackupStatus(status);
    } catch (e) {
      this.failBackup("backup", e);
    } finally {
      this.backupBusy = false;
      this.backupProgress = null;
    }
  }

  async listBackups(quiet = false): Promise<void> {
    if (!quiet) {
      this.loadingSnapshots = true;
      this.backupError = null;
    }
    try {
      this.snapshots = await invoke<BackupSnapshotInfo[]>("onedrive_list_backups", {
        interactive: !quiet,
      });
    } catch (e) {
      if (!quiet) {
        this.failBackup("list", e);
      }
    } finally {
      if (!quiet) {
        this.loadingSnapshots = false;
      }
    }
  }

  async restoreBackup(itemId: string): Promise<boolean> {
    this.restoringId = itemId;
    this.restoreProgress = { phase: "downloading", downloadedBytes: 0, totalBytes: 0 };
    this.backupError = null;
    try {
      const suggestions = await invoke<RestoreSuggestions>("onedrive_restore_backup", {
        itemId,
      });
      this.pendingSuggestions = suggestions;
      this.restoreReady = true;
      return true;
    } catch (e) {
      this.failBackup("restore", e);
      return false;
    } finally {
      this.restoringId = null;
      this.restoreProgress = null;
    }
  }

  async relaunchAfterRestore(): Promise<void> {
    await relaunch();
  }

  async applyRestoreSuggestions(
    folders: string[],
    mappings: Array<{ from: string; to: string }>,
    applyAudio: boolean,
    defaultLibraryPath: string | null = null,
  ): Promise<boolean> {
    const s = this.pendingSuggestions;
    this.backupError = null;
    try {
      await invoke("onedrive_apply_restore_suggestions", {
        folders,
        mappings,
        defaultLibraryPath,
        audioOutputBackend: applyAudio ? (s?.audioOutputBackend ?? null) : null,
        audioOutputDeviceId: applyAudio ? (s?.audioOutputDeviceId ?? null) : null,
      });
      this.pendingSuggestions = null;
      await collectionStore.refreshDirectories();
      if (folders.length > 0 || mappings.length > 0) {
        collectionStore.startScan(false, "manual");
      }
      return true;
    } catch (e) {
      this.failBackup("restore", e);
      return false;
    }
  }

  async dismissRestoreSuggestions(): Promise<void> {
    await invoke("onedrive_dismiss_restore_suggestions");
    this.pendingSuggestions = null;
  }

  destroy() {
    this.unlisten?.();
    this.unlisten = null;
    this.unlistenBackup?.();
    this.unlistenBackup = null;
    this.unlistenProgress?.();
    this.unlistenProgress = null;
    this.unlistenRestoreProgress?.();
    this.unlistenRestoreProgress = null;
    this.unlistenBrowserAuth?.();
    this.unlistenBrowserAuth = null;
    this.unlistenSync?.();
    this.unlistenSync = null;
    this.unlistenAuthExpired?.();
    this.unlistenAuthExpired = null;
    this.syncTaskActive = false;
    this.awaitingInitialSyncWalkthrough = false;
    this.showSyncWalkthrough = false;
    this.authExpired = false;
    this._authExpiredToastId = null;
    this.initialized = false;
  }
}

export const onedriveStore = new OneDriveStore();
