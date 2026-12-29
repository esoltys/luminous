import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";
import { formatCommandError } from "../utils/frontendError";
import { check as checkForUpdate, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { toastStore } from "./toast.svelte";
import { i18n } from "./i18n.svelte";

interface InstallFormatInfo {
  format: string;
  human_name: string;
  supports_self_update: boolean;
  is_portable?: boolean;
  source?: string | null;
}

type CheckStatus = "idle" | "checking" | "available" | "up-to-date" | "error";
type InstallStatus = "idle" | "downloading" | "ready-to-restart" | "error";
type UpdatePolicy = "never" | "notify" | "auto";
interface DownloadProgress {
  downloaded: number;
  total: number | null;
}

const UPDATE_CHECK_INTERVAL_MS = 4 * 60 * 60 * 1000; // 4 hours
const RELEASES_URL = "https://github.com/esoltys/luminous/releases/latest";
export const MICROSOFT_STORE_URL = "https://apps.microsoft.com/detail/9PNQ2NFSQ7XW?cid=luminous";
export const MICROSOFT_STORE_APP_URL =
  "ms-windows-store://pdp/?productid=9pnq2nfsq7xw&cid=luminous";

class UpdaterStore {
  updateCheckEnabled = $state(false);
  updateAutoInstall = $state(false);

  installFormat = $state<InstallFormatInfo>({
    format: "unknown",
    human_name: "Desktop Application",
    supports_self_update: false,
    is_portable: false,
  });

  /** True once the backend has answered (or failed to), so "unknown" can be told from "not asked yet". */
  installFormatDetected = $state(false);

  checkStatus = $state<CheckStatus>("idle");
  updateAvailable = $state(false);
  latestVersion = $state("");
  releaseUrl = $state(RELEASES_URL);
  errorMessage = $state<string | null>(null);
  lastCheckedAt = $state<number | null>(null);

  get updatePolicy(): UpdatePolicy {
    if (!this.updateCheckEnabled) return "never";
    return this.updateAutoInstall ? "auto" : "notify";
  }

  // deb/rpm, Flatpak, and MSIX installs are all updated by something other
  // than us — apt/dnf, `flatpak update`, or the Microsoft Store — and GitHub
  // releases aren't even the same artifact stream for any of them (Flatpak's
  // update source is the shared OSTree repo, not a GitHub release asset).
  // The check/notify/auto-install UI is meaningless there, so callers use
  // this to swap in "managed by X" messaging instead of a control panel
  // with nothing it can do.
  get externallyManagedFormat(): "deb" | "rpm" | "msix" | "flatpak" | null {
    switch (this.installFormat.format) {
      case "deb":
      case "rpm":
      case "msix":
      case "flatpak":
        return this.installFormat.format;
      default:
        return null;
    }
  }

  /** A Microsoft Store (MSIX) install, the one build that carries the paid add-ons. */
  get isStoreInstall(): boolean {
    return this.installFormat.format === "msix";
  }

  get isExternallyManaged(): boolean {
    return this.externallyManagedFormat !== null;
  }

  installStatus = $state<InstallStatus>("idle");
  downloadProgress = $state<DownloadProgress | null>(null);

  private intervalTimer: ReturnType<typeof setInterval> | null = null;
  private pendingUpdate: Update | null = null;
  private initialized = false;
  private events = createEventScope(import.meta.hot);

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    try {
      // 1. Fetch install format from backend
      try {
        const fmt = await invoke<InstallFormatInfo>("get_install_format");
        if (fmt) {
          this.installFormat = fmt;
        }
      } catch (err) {
        console.error("Failed to detect install format:", err);
      }
      this.installFormatDetected = true;

      // Externally-managed installs never check or install updates themselves —
      // stored preferences are irrelevant, and there's nothing to poll for.
      if (this.isExternallyManaged) {
        this.updateCheckEnabled = false;
        return;
      }

      // 2. Load preferences
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      if (settings?.update_check_enabled === "false") {
        this.updateCheckEnabled = false;
      } else {
        this.updateCheckEnabled = true;
      }
      if (settings?.update_auto_install === "true") {
        this.updateAutoInstall = true;
      }

      // Back online: catch up on the check that was skipped while offline.
      void this.events
        .listen<boolean>("online-mode-changed", (event) => {
          if (event.payload && this.updateCheckEnabled) void this.checkForUpdates();
        })
        .catch(() => {});

      // 3. Perform check & setup interval if enabled
      if (this.updateCheckEnabled) {
        this.startPeriodicCheck();
        await this.checkForUpdates();
      }
    } catch (e) {
      console.error("Failed to initialize updater store:", e);
    }
  }

  async setUpdateCheckEnabled(enabled: boolean) {
    this.updateCheckEnabled = enabled;
    if (!enabled) {
      this.updateAutoInstall = false;
      await invoke("set_app_setting", { key: "update_auto_install", value: "false" });
      this.stopPeriodicCheck();
    } else {
      this.startPeriodicCheck();
      this.checkForUpdates();
    }
    try {
      await invoke("set_app_setting", { key: "update_check_enabled", value: String(enabled) });
    } catch (e) {
      console.error("Failed to save update_check_enabled setting:", e);
    }
  }

  async setUpdateAutoInstall(enabled: boolean) {
    this.updateAutoInstall = enabled;
    try {
      await invoke("set_app_setting", { key: "update_auto_install", value: String(enabled) });
    } catch (e) {
      console.error("Failed to save update_auto_install setting:", e);
    }
    if (
      enabled &&
      this.updateAvailable &&
      this.installFormat.supports_self_update &&
      this.installStatus === "idle"
    ) {
      this.downloadAndInstall();
    }
  }

  async setUpdatePolicy(policy: UpdatePolicy) {
    if (policy === "never") {
      if (this.updateCheckEnabled) await this.setUpdateCheckEnabled(false);
      return;
    }
    if (!this.updateCheckEnabled) await this.setUpdateCheckEnabled(true);
    const wantsAutoInstall = policy === "auto";
    if (this.updateAutoInstall !== wantsAutoInstall)
      await this.setUpdateAutoInstall(wantsAutoInstall);
  }

  startPeriodicCheck() {
    this.stopPeriodicCheck();
    this.intervalTimer = setInterval(() => {
      if (this.updateCheckEnabled) {
        this.checkForUpdates();
      }
    }, UPDATE_CHECK_INTERVAL_MS);
  }

  stopPeriodicCheck() {
    if (this.intervalTimer) {
      clearInterval(this.intervalTimer);
      this.intervalTimer = null;
    }
  }

  /** Offline master toggle (#1398). Asks the backend rather than `prefs` so a
   * check fired during boot can't beat the prefs store loading the value. */
  private async isOnline(): Promise<boolean> {
    try {
      return (await invoke<boolean>("is_context_enrichment_enabled")) !== false;
    } catch {
      return true;
    }
  }

  async checkForUpdates() {
    if (this.isExternallyManaged) return;

    if (!(await this.isOnline())) return;

    // Never clobber an in-flight download or one already sitting ready to
    // restart — re-checking (the periodic timer, or another manual click)
    // would silently close and discard `pendingUpdate`, and a later restart
    // click would then call `install()` on a fresh Update that was never
    // actually downloaded, which the plugin rejects.
    if (this.installStatus === "downloading" || this.installStatus === "ready-to-restart") {
      return;
    }

    this.checkStatus = "checking";
    this.errorMessage = null;
    this.installStatus = "idle";
    this.downloadProgress = null;

    if (this.pendingUpdate) {
      await this.pendingUpdate.close();
      this.pendingUpdate = null;
    }

    try {
      const update = await checkForUpdate();
      this.lastCheckedAt = Date.now();

      if (update) {
        this.pendingUpdate = update;
        this.updateAvailable = true;
        this.latestVersion = `v${update.version}`;
        this.releaseUrl = `https://github.com/esoltys/luminous/releases/tag/v${update.version}`;
        this.checkStatus = "available";

        if (this.updateAutoInstall && this.installFormat.supports_self_update) {
          this.downloadAndInstall();
        }
      } else {
        this.updateAvailable = false;
        this.checkStatus = "up-to-date";
      }
    } catch (err: unknown) {
      console.warn("Update check failed:", err);
      this.checkStatus = "error";
      this.errorMessage = formatCommandError(err, i18n.t("settings.updateServerNoResponse"));
    }
  }

  async downloadAndInstall() {
    if (
      !this.pendingUpdate ||
      !this.installFormat.supports_self_update ||
      this.installStatus === "downloading"
    ) {
      return;
    }
    if (!(await this.isOnline())) return;

    this.installStatus = "downloading";
    this.downloadProgress = { downloaded: 0, total: null };
    this.errorMessage = null;

    try {
      // Deliberately `download()` only, not `downloadAndInstall()`: on Windows the
      // native install step exits the process synchronously (`std::process::exit(0)`
      // inside the plugin's Rust installer call) before this promise could ever
      // resolve, so `installStatus` would never reach "ready-to-restart" and the
      // user would never see a restart prompt — the update would silently install
      // and relaunch the app out from under them. Installing is deferred to
      // `restartNow()`, run only once the user acts on the prompt.
      await this.pendingUpdate.download((event) => {
        switch (event.event) {
          case "Started":
            this.downloadProgress = { downloaded: 0, total: event.data.contentLength ?? null };
            break;
          case "Progress":
            if (this.downloadProgress) {
              this.downloadProgress = {
                downloaded: this.downloadProgress.downloaded + event.data.chunkLength,
                total: this.downloadProgress.total,
              };
            }
            break;
          case "Finished":
            break;
        }
      });
      this.installStatus = "ready-to-restart";
      toastStore.show(
        i18n.t(
          "settings.updateReadyToRestart",
          {},
          "Update downloaded — restart to finish installing.",
        ),
        "success",
        undefined,
        undefined,
        {
          label: i18n.t("settings.updateRestartBtn", {}, "Restart to update"),
          onClick: () => this.restartNow(),
          icon: "refresh",
        },
      );
    } catch (err: unknown) {
      console.error("Failed to download and install update:", err);
      this.installStatus = "error";
      this.errorMessage = formatCommandError(err, i18n.t("settings.updateDownloadFailed"));
    }
  }

  async restartNow() {
    try {
      // `install()` performs the actual file replacement. On Windows this exits the
      // current process itself and the installer relaunches the app, so `relaunch()`
      // below is unreachable there; on macOS/Linux `install()` just swaps files and
      // relaunch() is what actually restarts the app.
      if (this.pendingUpdate) {
        await this.pendingUpdate.install();
      }
      await relaunch();
    } catch (err) {
      console.error("Failed to restart for update:", err);
      this.installStatus = "error";
      this.errorMessage = formatCommandError(err, i18n.t("settings.updateRestartFailed"));
      toastStore.show(i18n.t("settings.updateInstallError"), "error");
    }
  }

  /** Stops listening to backend events and clears background timers. */
  dispose() {
    this.stopPeriodicCheck();
    this.events.dispose();
    this.initialized = false;
  }
}

export const updaterStore = new UpdaterStore();
