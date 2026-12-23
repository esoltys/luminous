import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type {
  ConnectedDevice,
  DeviceSyncState,
  SyncProgress,
  SyncSettings,
  SyncSummary,
} from "../types";

const handlers = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, callback: (event: { payload: unknown }) => void) => {
    handlers.set(event, callback);
    return () => {};
  }),
}));

const walkman: ConnectedDevice = {
  id: "E:\\",
  kind: "massStorage",
  model: null,
  defaultName: "Walkman",
  storages: [],
  profile: { nickname: null } as ConnectedDevice["profile"],
  lastSyncedAt: null,
};

let running = false;
let ejectError: string | null = null;
/** The selection the backend has saved; planning saves the one it is given. */
let saved: SyncSettings = { storageId: null, sources: [], unselected: "remove" };
function backend() {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd === "get_connected_devices") return [walkman];
    if (cmd === "get_device_sync_state") {
      return { settings: saved, lastSummary: null, running } satisfies DeviceSyncState;
    }
    if (cmd === "preview_device_sync") {
      saved = (args as { settings: SyncSettings }).settings;
      return { planId: "plan" };
    }
    if (cmd === "eject_device" && ejectError) throw ejectError;
    return null;
  });
}
backend();

import { devicesStore } from "./devices.svelte";
import { failureListStore } from "./failureList.svelte";
import { i18n } from "./i18n.svelte";
import { toastStore } from "./toast.svelte";
import { navigationStore } from "./navigation.svelte";

/** The text and variant of every toast on screen. */
const toastsShown = () => toastStore.messages.map((m) => [m.text, m.variant]);

function progress(): SyncProgress {
  return {
    deviceId: walkman.id,
    step: { kind: "copying", song: { artist: "A", album: null, title: "T" } },
    songsDone: 3,
    songsTotal: 10,
    bytesDone: 1,
    bytesTotal: 10,
    bytesPerSec: null,
    etaSecs: null,
  };
}

function summary(outcome: SyncSummary["outcome"], failures = 0): SyncSummary {
  return {
    deviceId: walkman.id,
    outcome,
    finishedAt: 0,
    songsWritten: 7,
    songsPlanned: 10,
    converted: 0,
    removed: 0,
    playlistFiles: 0,
    folderArt: 0,
    failures: Array.from({ length: failures }, (_, i) => ({
      path: `${i}.flac`,
      song: { artist: null, album: null, title: null },
      reason: "fileChanged" as const,
      message: "",
    })),
    plannedBytes: 0,
    writtenBytes: 0,
    plannedFreeAfterBytes: 0,
    freeAfterBytes: null,
  };
}

describe("devicesStore", () => {
  beforeEach(async () => {
    i18n.currentLocale = "en-CA";
    toastStore.messages = [];
    await vi.waitFor(() => expect(devicesStore.loaded).toBe(true));
    running = false;
    ejectError = null;
    saved = { storageId: null, sources: [], unselected: "remove" };
    backend();
    handlers.get("devices-changed")!({ payload: [walkman] });
    handlers.get("device-sync-finished")!({ payload: summary({ kind: "completed" }) });
    await vi.waitFor(() => expect(devicesStore.isSyncing(walkman.id)).toBe(false));
  });

  it("learns a sync is running from its progress, and that it ended from the backend", async () => {
    handlers.get("device-sync-progress")!({ payload: progress() });
    expect(devicesStore.isSyncing(walkman.id)).toBe(true);
    expect(devicesStore.syncingId).toBe(walkman.id);

    handlers.get("device-sync-finished")!({ payload: summary({ kind: "stopped" }) });

    await vi.waitFor(() => expect(devicesStore.syncingId).toBeNull());
    expect(devicesStore.progress[walkman.id]).toBeUndefined();
  });

  it("names the device and the songs that failed when a sync finishes, and keeps the toast up", () => {
    handlers.get("device-sync-finished")!({ payload: summary({ kind: "completed" }, 2) });

    expect(toastsShown()).toContainEqual([
      "Sync to Walkman complete, but 2 songs couldn't be copied.",
      "warning",
    ]);
  });

  it("lists the failed songs from the notification's button", () => {
    handlers.get("device-sync-finished")!({ payload: summary({ kind: "completed" }, 2) });

    toastStore.messages.at(-1)!.action!.onClick();

    expect(failureListStore.shown?.failures).toHaveLength(2);
    failureListStore.shown = null;
  });

  it("says why a sync stopped and leads back to the Sync tab", () => {
    const view = vi.spyOn(navigationStore, "viewDevice").mockImplementation(() => {});
    handlers.get("device-sync-finished")!({
      payload: summary({
        kind: "failed",
        reason: "deviceDisconnected" as const,
        message: "os error 21",
      }),
    });

    const toast = toastStore.messages.at(-1)!;
    expect([toast.text, toast.detail]).toEqual([
      "The sync to Walkman stopped. The device was disconnected. Reconnect it, then sync again.",
      "os error 21",
    ]);
    toast.action!.onClick();
    expect(view).toHaveBeenCalledWith(walkman.id, "sync");
    view.mockRestore();
  });

  it("brings the progress drawer back after it was hidden", () => {
    devicesStore.drawerHidden = true;
    devicesStore.showProgress();
    expect(devicesStore.drawerHidden).toBe(false);
  });

  it("keeps the selection a folder was added to, so planning it later doesn't drop the folder", async () => {
    await devicesStore.refreshSyncState(walkman.id);

    expect(await devicesStore.addFolderToSync(walkman.id, "M:\Amon Amarth")).toBe(true);
    // What the device's Sync now plans when its Sync tab isn't open.
    await devicesStore.planSync(walkman.id, devicesStore.syncStates[walkman.id].settings);

    expect(saved.sources).toEqual([{ kind: "folder", path: "M:\Amon Amarth" }]);
  });

  it("adds a folder only once", async () => {
    expect(await devicesStore.addFolderToSync(walkman.id, "M:\Amon Amarth")).toBe(true);
    expect(await devicesStore.addFolderToSync(walkman.id, "M:\Amon Amarth")).toBe(false);
    expect(saved.sources).toHaveLength(1);
  });

  it("says why a device can't be ejected", async () => {
    ejectError = "device-in-use";

    await devicesStore.eject(walkman.id);

    expect(toastsShown()).toContainEqual([
      expect.stringContaining("another program is using files on it"),
      "error",
    ]);
  });

  it("adds an album or artist source to sync and shows a success toast", async () => {
    await devicesStore.refreshSyncState(walkman.id);

    const ok = await devicesStore.addToDeviceSync(
      walkman,
      { kind: "album", album: "Deliverance", artist: "Opeth" },
      "Deliverance",
    );
    expect(ok).toBe(true);
    expect(saved.sources).toContainEqual({ kind: "album", album: "Deliverance", artist: "Opeth" });
    expect(toastsShown()).toContainEqual(["Added Deliverance to Walkman's sync.", "success"]);

    // Adding the same source again reports already in sync
    const ok2 = await devicesStore.addToDeviceSync(
      walkman,
      { kind: "album", album: "Deliverance", artist: "Opeth" },
      "Deliverance",
    );
    expect(ok2).toBe(false);
    expect(toastsShown()).toContainEqual(["Deliverance is already in Walkman's sync.", "info"]);
  });

  it("adds multiple songs to sync and reports count in toast", async () => {
    await devicesStore.refreshSyncState(walkman.id);

    const count = await devicesStore.addSongsToSync(walkman, [101, 102, 103]);
    expect(count).toBe(true);
    expect(saved.sources).toEqual(
      expect.arrayContaining([
        { kind: "song", id: 101 },
        { kind: "song", id: 102 },
        { kind: "song", id: 103 },
      ]),
    );
    expect(toastsShown()).toContainEqual(["Added 3 songs to Walkman's sync.", "success"]);
  });

  it("removes a source from sync and shows a success toast", async () => {
    await devicesStore.refreshSyncState(walkman.id);
    await devicesStore.addToDeviceSync(
      walkman,
      { kind: "album", album: "Deliverance", artist: "Opeth" },
      "Deliverance",
    );

    const ok = await devicesStore.removeFromDeviceSync(
      walkman,
      { kind: "album", album: "Deliverance", artist: "Opeth" },
      "Deliverance",
    );
    expect(ok).toBe(true);
    expect(saved.sources).not.toContainEqual({
      kind: "album",
      album: "Deliverance",
      artist: "Opeth",
    });
    expect(toastsShown()).toContainEqual(["Removed Deliverance from Walkman's sync.", "success"]);
  });

  it("toggles device sync state between added and removed", async () => {
    await devicesStore.refreshSyncState(walkman.id);

    // Toggle on
    await devicesStore.toggleDeviceSync(
      walkman,
      { kind: "album", album: "Deliverance", artist: "Opeth" },
      "Deliverance",
    );
    expect(
      devicesStore.isSourceInSync(walkman.id, {
        kind: "album",
        album: "Deliverance",
        artist: "Opeth",
      }),
    ).toBe(true);
    expect(toastsShown()).toContainEqual(["Added Deliverance to Walkman's sync.", "success"]);

    // Toggle off
    await devicesStore.toggleDeviceSync(
      walkman,
      { kind: "album", album: "Deliverance", artist: "Opeth" },
      "Deliverance",
    );
    expect(
      devicesStore.isSourceInSync(walkman.id, {
        kind: "album",
        album: "Deliverance",
        artist: "Opeth",
      }),
    ).toBe(false);
    expect(toastsShown()).toContainEqual(["Removed Deliverance from Walkman's sync.", "success"]);
  });
});
