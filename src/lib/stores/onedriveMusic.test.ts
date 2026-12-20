import { describe, it, expect, beforeEach } from "vitest";
import { onedriveMusicStore, type OneDriveMusicFolder } from "./onedriveMusic.svelte";

const folder = (id: number, name: string): OneDriveMusicFolder => ({
  id,
  driveId: "d",
  itemId: `root-${id}`,
  name,
  path: `/${name}`,
  nickname: null,
  icon: null,
  color: null,
  lastSyncedAt: null,
  songCount: 0,
});

describe("onedriveMusicStore.folderOf", () => {
  beforeEach(() => {
    onedriveMusicStore.folders = [folder(1, "Rock"), folder(2, "Jazz")];
    onedriveMusicStore.itemFolders = { a: 1, b: 2 };
  });

  it("finds the picked folder a OneDrive song location is in", () => {
    expect(onedriveMusicStore.folderOf("onedrive://d/a")?.name).toBe("Rock");
    expect(onedriveMusicStore.folderOf("onedrive://d/b")?.name).toBe("Jazz");
  });

  it("finds none for an unknown item or another kind of path", () => {
    expect(onedriveMusicStore.folderOf("onedrive://d/zzz")).toBeUndefined();
    expect(onedriveMusicStore.folderOf("subsonic://1/a")).toBeUndefined();
    expect(onedriveMusicStore.folderOf(null)).toBeUndefined();
  });
});

describe("onedriveMusicStore.handleProgress", () => {
  beforeEach(() => {
    onedriveMusicStore.syncing = false;
    onedriveMusicStore.progress = null;
    onedriveMusicStore.error = null;
    onedriveMusicStore.unreadableFiles = 0;
  });

  it("tracks the full scan lifecycle from listing to completion and clears stale errors on start", () => {
    onedriveMusicStore.error = "previous failure";

    onedriveMusicStore.handleProgress({
      toRead: 0,
      read: 0,
      added: 0,
      updated: 0,
      removed: 0,
      errors: 0,
      done: false,
    });
    expect(onedriveMusicStore.syncing).toBe(true);
    expect(onedriveMusicStore.progress?.toRead).toBe(0);
    expect(onedriveMusicStore.error).toBeNull();

    onedriveMusicStore.handleProgress({
      toRead: 85,
      read: 12,
      added: 0,
      updated: 0,
      removed: 0,
      errors: 0,
      done: false,
    });
    expect(onedriveMusicStore.syncing).toBe(true);
    expect(onedriveMusicStore.progress?.read).toBe(12);
    expect(onedriveMusicStore.progress?.toRead).toBe(85);

    onedriveMusicStore.handleProgress({
      toRead: 85,
      read: 85,
      added: 85,
      updated: 0,
      removed: 0,
      errors: 2,
      done: true,
    });
    expect(onedriveMusicStore.syncing).toBe(false);
    expect(onedriveMusicStore.progress).toBeNull();
    expect(onedriveMusicStore.unreadableFiles).toBe(2);
    expect(onedriveMusicStore.error).toBeNull();
  });

  it("surfaces terminal scan errors emitted on done", () => {
    onedriveMusicStore.handleProgress({
      toRead: 0,
      read: 0,
      added: 0,
      updated: 0,
      removed: 0,
      errors: 0,
      done: true,
      error: "Graph API unavailable",
    });
    expect(onedriveMusicStore.syncing).toBe(false);
    expect(onedriveMusicStore.progress).toBeNull();
    expect(onedriveMusicStore.error).toBe("Graph API unavailable");
  });
});
