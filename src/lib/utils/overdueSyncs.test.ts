import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { onedriveStore } from "../stores/onedrive.svelte";
import { onedriveMusicStore } from "../stores/onedriveMusic.svelte";
import { mockIpc } from "../testing/mockIpc";
import { prefs } from "../stores/prefs.svelte";
import { toastStore } from "../stores/toast.svelte";
import { isOverdue, offerOverdueSyncs } from "./overdueSyncs";

const DAY = 86_400;
const NOW = 1_800_000_000;

const server = (over: object) => ({
  id: 1,
  name: "Attic",
  enabled: true,
  autoSyncEnabled: true,
  syncStatus: "idle",
  syncIntervalMinutes: 24 * 60,
  createdAt: NOW - 30 * DAY,
  lastSyncedAt: NOW - 3 * DAY,
  ...over,
});

function backend(webdav: object[], settings: Record<string, string> = {}) {
  mockIpc((cmd) => {
    if (cmd === "list_webdav_servers") return webdav;
    if (cmd === "list_subsonic_servers") return [];
    if (cmd === "get_all_app_settings") return settings;
    if (cmd === "get_radio_directory_status") return { optedIn: false };
    if (cmd === "sync_webdav_server") return { added: 0, updated: 0, removed: 0, errors: 0 };
    return undefined;
  });
}

const toastTexts = () => toastStore.messages.map((m) => m.text);

/** What was saved as answered, if anything was. */
function answer(): Record<string, number> | undefined {
  const call = vi.mocked(invoke).mock.calls.find(([cmd]) => cmd === "set_app_setting");
  return call && JSON.parse((call[1] as { value: string }).value);
}

describe("isOverdue", () => {
  const source = (lastSyncedAt: number | null, intervalS?: number) => ({
    id: "a",
    name: "a",
    lastSyncedAt,
    intervalS,
    run: async () => {},
  });

  it("waits two days, or two intervals when that is longer", () => {
    expect(isOverdue(source(NOW - 2 * DAY), NOW)).toBe(false);
    expect(isOverdue(source(NOW - 2 * DAY - 1), NOW)).toBe(true);
    expect(isOverdue(source(NOW - 10 * DAY, 7 * DAY), NOW)).toBe(false);
    expect(isOverdue(source(NOW - 15 * DAY, 7 * DAY), NOW)).toBe(true);
    expect(isOverdue(source(null), NOW)).toBe(false);
  });
});

describe("offerOverdueSyncs", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockClear();
    appSettingsStore.resetForTest();
    for (const msg of [...toastStore.messages]) toastStore.dismiss(msg.id);
    vi.spyOn(onedriveStore, "init").mockResolvedValue();
    vi.spyOn(onedriveMusicStore, "load").mockResolvedValue();
    onedriveStore.backupEnabled = false;
    onedriveStore.syncEnabled = false;
    prefs.onlineEnabled = true;
    toastStore.preferences = {};
  });

  it("raises one notification naming every overdue source", async () => {
    backend([server({}), server({ id: 2, name: "Shed" }), server({ id: 3, lastSyncedAt: NOW })]);

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual(["Not synced in a while: Attic and Shed."]);
    expect(toastStore.messages[0].action?.label).toBe("Sync now");
    expect(answer()).toBeUndefined();
  });

  it("remembers the sources when the user closes it", async () => {
    backend([server({})]);
    await offerOverdueSyncs(NOW);

    toastStore.close(toastStore.messages[0].id);

    expect(answer()).toHaveProperty("webdav-1");
  });

  it("remembers nothing when a low priority one closes by itself", async () => {
    backend([server({})]);
    toastStore.preferences = { devices: "low" };
    vi.useFakeTimers();

    await offerOverdueSyncs(NOW);
    expect(toastStore.messages).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(60_000);

    expect(toastTexts()).toEqual([]);
    expect(answer()).toBeUndefined();
    vi.useRealTimers();
  });

  it("remembers nothing when the type is turned off", async () => {
    backend([server({})]);
    toastStore.preferences = { devices: "off" };

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual([]);
    expect(answer()).toBeUndefined();
  });

  it("waits for a minimized window to be shown", async () => {
    backend([server({})]);
    const appWindow = getCurrentWindow();
    let focus = (_: { payload: boolean }) => {};
    vi.mocked(appWindow.isMinimized).mockResolvedValue(true);
    vi.mocked(appWindow.onFocusChanged).mockImplementation(async (handler) => {
      focus = handler as typeof focus;
      return () => {};
    });

    const offering = offerOverdueSyncs(NOW);
    await vi.waitFor(() => expect(appWindow.onFocusChanged).toHaveBeenCalled());
    expect(toastTexts()).toEqual([]);
    vi.mocked(appWindow.isMinimized).mockResolvedValue(false);
    focus({ payload: true });
    await offering;

    expect(toastTexts()).toEqual(["Not synced in a while: Attic."]);
  });

  it("syncs what it named when accepted without probing connections", async () => {
    backend([server({})]);
    await offerOverdueSyncs(NOW);

    toastStore.messages[0].action?.onClick();

    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("sync_webdav_server", { id: 1 }));
    expect(invoke).not.toHaveBeenCalledWith("check_webdav_connection", expect.anything());
  });

  it("shows an error toast when an accepted server sync fails", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    mockIpc((cmd) => {
      if (cmd === "list_webdav_servers") return [server({})];
      if (cmd === "list_subsonic_servers") return [];
      if (cmd === "get_all_app_settings") return {};
      if (cmd === "get_radio_directory_status") return { optedIn: false };
      if (cmd === "sync_webdav_server") throw new Error("server unreachable");
      return undefined;
    });
    await offerOverdueSyncs(NOW);

    toastStore.messages[0].action?.onClick();

    await vi.waitFor(() =>
      expect(
        toastStore.messages.some((m) => m.variant === "error" && m.text === "server unreachable"),
      ).toBe(true),
    );
    expect(invoke).not.toHaveBeenCalledWith("check_webdav_connection", expect.anything());
  });

  it("stays quiet about a source offered in the last three days", async () => {
    backend([server({})], {
      overdue_sync_answered: JSON.stringify({ "webdav-1": NOW - 2 * DAY }),
    });

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual([]);
  });

  it("treats a stored null JSON answer as empty", async () => {
    backend([server({})], { overdue_sync_answered: "null" });

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual(["Not synced in a while: Attic."]);
    toastStore.close(toastStore.messages[0].id);
    expect(answer()).toHaveProperty("webdav-1");
  });

  it("does nothing when loading app settings fails", async () => {
    const errSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    mockIpc((cmd) => {
      if (cmd === "get_all_app_settings") throw new Error("db unavailable");
      return undefined;
    });

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual([]);
    expect(answer()).toBeUndefined();
    errSpy.mockRestore();
  });

  it("says nothing while offline", async () => {
    backend([server({})]);
    prefs.onlineEnabled = false;

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual([]);
  });

  it("asks a signed-out user to sign in instead of offering a sync", async () => {
    backend([]);
    onedriveStore.signedIn = false;
    onedriveStore.backupEnabled = true;
    onedriveStore.lastBackupAtEpoch = NOW - 3 * DAY;

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual([
      "Not synced in a while: OneDrive backup. Sign in to OneDrive to sync OneDrive backup.",
    ]);
    expect(toastStore.messages[0].action?.label).toBe("Open settings");
  });
});
