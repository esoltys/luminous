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
