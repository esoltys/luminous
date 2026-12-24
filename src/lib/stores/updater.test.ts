import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { updaterStore } from "./updater.svelte";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { toastStore } from "./toast.svelte";

function fakeUpdate(overrides: Partial<{ version: string }> = {}) {
  return {
    version: overrides.version ?? "1.2.3",
    currentVersion: "1.0.0",
    download: vi.fn().mockResolvedValue(undefined),
    install: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
  } as any;
}

describe("UpdaterStore", () => {
  beforeEach(() => {
    (updaterStore as any).initialized = false;
    updaterStore.updateCheckEnabled = false;
    updaterStore.updateAutoInstall = false;
    updaterStore.checkStatus = "idle";
    updaterStore.updateAvailable = false;
    updaterStore.latestVersion = "";
    updaterStore.releaseUrl = "";
    updaterStore.errorMessage = null;
    updaterStore.installStatus = "idle";
    updaterStore.downloadProgress = null;
    updaterStore.lastCheckedAt = null;
    updaterStore.installFormat = {
      format: "windows_setup",
      human_name: "Windows Installer (.exe / .msi)",
      supports_self_update: true,
    };
    updaterStore.stopPeriodicCheck();
    vi.mocked(check).mockReset().mockResolvedValue(null);
    vi.mocked(relaunch).mockReset().mockResolvedValue(undefined);
  });

  it("init() defaults updateCheckEnabled to true and triggers check", async () => {
    vi.mocked(check).mockResolvedValueOnce(null);
    await updaterStore.init();
    await Promise.resolve();
    await Promise.resolve();

    expect(updaterStore.updateCheckEnabled).toBe(true);
    expect(updaterStore.checkStatus).toBe("up-to-date");
  });

  it("checkForUpdates() makes no request while Offline (#1398)", async () => {
    const core = await import("@tauri-apps/api/core");
    vi.mocked(core.invoke).mockResolvedValueOnce(false);

    await updaterStore.checkForUpdates();

    expect(check).not.toHaveBeenCalled();
  });

  it("init() is idempotent on subsequent calls", async () => {
    vi.mocked(check).mockResolvedValueOnce(null);
    await updaterStore.init();

    const checkCallsAfterFirstInit = vi.mocked(check).mock.calls.length;
    await updaterStore.init();
    expect(vi.mocked(check).mock.calls.length).toBe(checkCallsAfterFirstInit);
  });

  it("toggles updateCheckEnabled and stops auto-install if disabled", async () => {
    await updaterStore.setUpdateCheckEnabled(true);
    expect(updaterStore.updateCheckEnabled).toBe(true);

    await updaterStore.setUpdateAutoInstall(true);
    expect(updaterStore.updateAutoInstall).toBe(true);

    await updaterStore.setUpdateCheckEnabled(false);
    expect(updaterStore.updateCheckEnabled).toBe(false);
    expect(updaterStore.updateAutoInstall).toBe(false);
  });

  it("marks an update available when the plugin finds a newer version", async () => {
    vi.mocked(check).mockResolvedValueOnce(fakeUpdate({ version: "2.0.0" }));

    await updaterStore.checkForUpdates();

    expect(updaterStore.checkStatus).toBe("available");
    expect(updaterStore.updateAvailable).toBe(true);
    expect(updaterStore.latestVersion).toBe("v2.0.0");
  });

  it("marks up-to-date when the plugin finds no update", async () => {
    vi.mocked(check).mockResolvedValueOnce(null);

    await updaterStore.checkForUpdates();

    expect(updaterStore.checkStatus).toBe("up-to-date");
    expect(updaterStore.updateAvailable).toBe(false);
  });

  it("surfaces a raw string rejection (as Tauri command errors arrive) as errorMessage, not a generic fallback", async () => {
    // Tauri command failures reject with the raw Rust `Err(String)`, not an `Error` instance —
    // `err.message` on a string is `undefined`, so a naive `err?.message || fallback` always
    // produced the same fallback text, regardless of the real reason.
    vi.mocked(check).mockRejectedValueOnce("Could not fetch a valid release JSON");

    await updaterStore.checkForUpdates();

    expect(updaterStore.checkStatus).toBe("error");
    expect(updaterStore.errorMessage).toBe("Could not fetch a valid release JSON");
  });

  it("auto-installs when updateAutoInstall is on and the format supports self-update", async () => {
    const update = fakeUpdate({ version: "2.0.0" });
    vi.mocked(check).mockResolvedValueOnce(update);
    updaterStore.updateAutoInstall = true;
    const install = vi.spyOn(updaterStore, "downloadAndInstall");

    await updaterStore.checkForUpdates();
    // checkForUpdates fires downloadAndInstall without awaiting it; await the real promise.
    await install.mock.results[0].value;

    expect(update.download).toHaveBeenCalled();
    install.mockRestore();
  });

  it("does not auto-install when the format does not support self-update", async () => {
    updaterStore.installFormat = {
      format: "deb",
      human_name: "Debian Package (.deb)",
      supports_self_update: false,
    };
    const update = fakeUpdate({ version: "2.0.0" });
    vi.mocked(check).mockResolvedValueOnce(update);
    updaterStore.updateAutoInstall = true;

    await updaterStore.checkForUpdates();
    await Promise.resolve();

    expect(update.download).not.toHaveBeenCalled();
  });

  it("checkForUpdates is a no-op while a download is in flight or ready to restart, so it can't discard pendingUpdate out from under a later restart click", async () => {
    const update = fakeUpdate({ version: "2.0.0" });
    vi.mocked(check).mockResolvedValueOnce(update);
    await updaterStore.checkForUpdates();
    await updaterStore.downloadAndInstall();
    expect(updaterStore.installStatus).toBe("ready-to-restart");

    vi.mocked(check).mockClear();
    await updaterStore.checkForUpdates();

    expect(check).not.toHaveBeenCalled();
    expect(update.close).not.toHaveBeenCalled();
    expect(updaterStore.installStatus).toBe("ready-to-restart");

    await updaterStore.restartNow();
    expect(update.install).toHaveBeenCalled();
  });

  it("downloadAndInstall downloads only (not install) and transitions to ready-to-restart on success", async () => {
    const update = fakeUpdate({ version: "2.0.0" });
    vi.mocked(check).mockResolvedValueOnce(update);

    await updaterStore.checkForUpdates();
    await updaterStore.downloadAndInstall();

    expect(update.download).toHaveBeenCalled();
    expect(update.install).not.toHaveBeenCalled();
    expect(updaterStore.installStatus).toBe("ready-to-restart");
  });

  describe("downloadAndInstall toast notification", () => {
    afterEach(() => {
      vi.restoreAllMocks();
    });

    it("fires a persistent toast with a restart action on success", async () => {
      const showSpy = vi.spyOn(toastStore, "show");
      const update = fakeUpdate({ version: "2.0.0" });
      vi.mocked(check).mockResolvedValueOnce(update);

      await updaterStore.checkForUpdates();
      await updaterStore.downloadAndInstall();

      expect(showSpy).toHaveBeenCalledTimes(1);
      const [, variant, durationMs, url, action] = showSpy.mock.calls[0];
      expect(variant).toBe("success");
      expect(durationMs).toBeUndefined();
      expect(url).toBeUndefined();
      expect(action).toEqual({
        label: expect.any(String),
        onClick: expect.any(Function),
        icon: "refresh",
      });
    });

    it("wires the toast's restart action to restartNow(), which installs then relaunches", async () => {
      const showSpy = vi.spyOn(toastStore, "show");
      const update = fakeUpdate({ version: "2.0.0" });
      vi.mocked(check).mockResolvedValueOnce(update);

      await updaterStore.checkForUpdates();
      await updaterStore.downloadAndInstall();

      const action = showSpy.mock.calls[0][4];
      action!.onClick();
      await Promise.resolve();
      await Promise.resolve();

      expect(update.install).toHaveBeenCalled();
      expect(relaunch).toHaveBeenCalled();
    });
  });

  it("restartNow calls relaunch", async () => {
    await updaterStore.restartNow();
    expect(relaunch).toHaveBeenCalled();
  });

  it("restartNow installs the pending update before relaunching", async () => {
    const update = fakeUpdate({ version: "2.0.0" });
    vi.mocked(check).mockResolvedValueOnce(update);
    await updaterStore.checkForUpdates();

    await updaterStore.restartNow();

    expect(update.install).toHaveBeenCalled();
    expect(relaunch).toHaveBeenCalled();
  });

  it("restartNow surfaces a visible error instead of silently failing when install() rejects", async () => {
    // e.g. `pendingUpdate` got replaced by a fresh, not-yet-downloaded Update
    // object — the plugin's `install()` rejects with "called before download".
    const update = fakeUpdate({ version: "2.0.0" });
    update.install = vi
      .fn()
      .mockRejectedValue(new Error("Update.install called before Update.download"));
    vi.mocked(check).mockResolvedValueOnce(update);
    await updaterStore.checkForUpdates();
    const showSpy = vi.spyOn(toastStore, "show");

    await updaterStore.restartNow();

    expect(relaunch).not.toHaveBeenCalled();
    expect(updaterStore.installStatus).toBe("error");
    expect(updaterStore.errorMessage).toBe("Update.install called before Update.download");
    expect(showSpy).toHaveBeenCalledWith(expect.any(String), "error");

    showSpy.mockRestore();
  });

  it("records lastCheckedAt after a successful check", async () => {
    vi.mocked(check).mockResolvedValueOnce(null);
    expect(updaterStore.lastCheckedAt).toBe(null);

    await updaterStore.checkForUpdates();

    expect(updaterStore.lastCheckedAt).toEqual(expect.any(Number));
  });

  it("does not record lastCheckedAt when the check errors", async () => {
    vi.mocked(check).mockRejectedValueOnce("network down");

    await updaterStore.checkForUpdates();

    expect(updaterStore.lastCheckedAt).toBe(null);
  });

  it("isStoreInstall is true only for an MSIX install", () => {
    for (const [format, expected] of [
      ["msix", true],
      ["windows_setup", false],
      ["flatpak", false],
      ["unknown", false],
    ] as const) {
      updaterStore.installFormat = { format, human_name: format, supports_self_update: false };
      expect(updaterStore.isStoreInstall).toBe(expected);
    }
  });

  describe("externallyManagedFormat / isExternallyManaged", () => {
    it("is set for deb, rpm, msix, and flatpak installs, and null otherwise", () => {
      for (const format of ["deb", "rpm", "msix", "flatpak"] as const) {
        updaterStore.installFormat = { format, human_name: format, supports_self_update: false };
        expect(updaterStore.externallyManagedFormat).toBe(format);
        expect(updaterStore.isExternallyManaged).toBe(true);
      }

      for (const format of [
        "windows_setup",
        "appimage",
        "snap",
        "system_pkg",
        "linux_generic",
        "unknown",
      ]) {
        updaterStore.installFormat = { format, human_name: format, supports_self_update: false };
        expect(updaterStore.externallyManagedFormat).toBe(null);
        expect(updaterStore.isExternallyManaged).toBe(false);
      }
    });

    it("init() disables checking and never calls the updater plugin for externally-managed formats", async () => {
      const { invoke } = await import("@tauri-apps/api/core");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === "get_install_format") {
          return Promise.resolve({
            format: "msix",
            human_name: "Microsoft Store",
            supports_self_update: false,
          });
        }
        return Promise.resolve({});
      });

      await updaterStore.init();
      await Promise.resolve();

      expect(updaterStore.updateCheckEnabled).toBe(false);
      expect(updaterStore.isExternallyManaged).toBe(true);
      expect(check).not.toHaveBeenCalled();
    });

    it("checkForUpdates() is a no-op for externally-managed formats even if called directly", async () => {
      for (const format of ["deb", "rpm", "msix", "flatpak"] as const) {
        updaterStore.installFormat = { format, human_name: format, supports_self_update: false };
        updaterStore.checkStatus = "idle";
        vi.mocked(check).mockResolvedValueOnce(fakeUpdate());

        await updaterStore.checkForUpdates();

        expect(check).not.toHaveBeenCalled();
        expect(updaterStore.checkStatus).toBe("idle");
      }
    });
  });

  describe("updatePolicy", () => {
    it("derives never/notify/auto from the underlying toggles", () => {
      updaterStore.updateCheckEnabled = false;
      updaterStore.updateAutoInstall = false;
      expect(updaterStore.updatePolicy).toBe("never");

      updaterStore.updateCheckEnabled = true;
      updaterStore.updateAutoInstall = false;
      expect(updaterStore.updatePolicy).toBe("notify");

      updaterStore.updateAutoInstall = true;
      expect(updaterStore.updatePolicy).toBe("auto");
    });

    it("setUpdatePolicy('never') disables checks and auto-install", async () => {
      await updaterStore.setUpdatePolicy("auto");
      expect(updaterStore.updatePolicy).toBe("auto");

      await updaterStore.setUpdatePolicy("never");
      expect(updaterStore.updateCheckEnabled).toBe(false);
      expect(updaterStore.updateAutoInstall).toBe(false);
    });

    it("setUpdatePolicy('notify') enables checks without auto-install", async () => {
      await updaterStore.setUpdatePolicy("notify");
      expect(updaterStore.updateCheckEnabled).toBe(true);
      expect(updaterStore.updateAutoInstall).toBe(false);
    });

    it("setUpdatePolicy('auto') enables checks and auto-install", async () => {
      const update = fakeUpdate({ version: "2.0.0" });
      vi.mocked(check).mockResolvedValueOnce(update);

      await updaterStore.setUpdatePolicy("auto");

      expect(updaterStore.updateCheckEnabled).toBe(true);
      expect(updaterStore.updateAutoInstall).toBe(true);
    });

    it("handles portable install format without error", () => {
      updaterStore.installFormat = {
        format: "windows_portable",
        human_name: "Windows Portable",
        supports_self_update: false,
        is_portable: true,
      };
      expect(updaterStore.installFormat.is_portable).toBe(true);
      expect(updaterStore.installFormat.supports_self_update).toBe(false);
      expect(updaterStore.isExternallyManaged).toBe(false);
    });

    it("stores and preserves install source for Flatpak", async () => {
      const { invoke } = await import("@tauri-apps/api/core");
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === "get_install_format") {
          return Promise.resolve({
            format: "flatpak",
            human_name: "Flatpak",
            supports_self_update: false,
            source: "esoltys.dev",
          });
        }
        return Promise.resolve({});
      });

      await updaterStore.init();
      await Promise.resolve();

      expect(updaterStore.installFormat.format).toBe("flatpak");
      expect(updaterStore.installFormat.source).toBe("esoltys.dev");
      expect(updaterStore.isExternallyManaged).toBe(true);
    });
  });
});
