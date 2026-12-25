import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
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
    return undefined;
  });
}

const toastTexts = () => toastStore.messages.map((m) => m.text);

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
    for (const msg of [...toastStore.messages]) toastStore.dismiss(msg.id);
    vi.spyOn(onedriveStore, "init").mockResolvedValue();
    vi.spyOn(onedriveMusicStore, "load").mockResolvedValue();
    onedriveStore.backupEnabled = false;
    onedriveStore.syncEnabled = false;
    prefs.onlineEnabled = true;
  });

  it("raises one notification naming every overdue source and remembers it", async () => {
    backend([server({}), server({ id: 2, name: "Shed" }), server({ id: 3, lastSyncedAt: NOW })]);

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual(["Not synced in a while: Attic and Shed."]);
    expect(toastStore.messages[0].action?.label).toBe("Sync now");
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "overdue_sync_offered",
      value: JSON.stringify({ "webdav-1": NOW, "webdav-2": NOW }),
    });
  });

  it("syncs what it named when accepted", async () => {
    backend([server({})]);
    await offerOverdueSyncs(NOW);

    toastStore.messages[0].action?.onClick();

    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("sync_webdav_server", { id: 1 }));
  });

  it("stays quiet about a source offered in the last three days", async () => {
    backend([server({})], {
      overdue_sync_offered: JSON.stringify({ "webdav-1": NOW - 2 * DAY }),
    });

    await offerOverdueSyncs(NOW);

    expect(toastTexts()).toEqual([]);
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
