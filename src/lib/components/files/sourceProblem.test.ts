import { describe, it, expect, vi, beforeEach } from "vitest";
import { sourceNeedsAttention, sourceRemedy } from "./sourceProblem";
import { collectionStore } from "../../stores/collection.svelte";
import { navigationStore } from "../../stores/navigation.svelte";
import { onedriveStore } from "../../stores/onedrive.svelte";

describe("sourceRemedy", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    collectionStore.webdavServers = [];
    onedriveStore.signedIn = false;
  });

  it("opens the source's settings card", () => {
    const open = vi.spyOn(navigationStore, "openSettings").mockImplementation(() => {});
    const remedy = sourceRemedy({ kind: "webdav", id: 3 });
    expect(remedy?.reason).toBeNull();
    remedy?.run();
    expect(open).toHaveBeenCalledWith("sources", "source-webdav");
  });

  it("asks for a missing password where the settings window does", () => {
    const open = vi.spyOn(navigationStore, "openSettings").mockImplementation(() => {});
    collectionStore.webdavServers = [{ id: 3, needsPassword: true } as never];
    const remedy = sourceRemedy({ kind: "webdav", id: 3 });
    expect(remedy?.reason).toBe("Needs password to sync on this PC.");
    remedy?.run();
    expect(open).toHaveBeenCalledWith("sources", "password-webdav-3");
  });

  it("offers sign-in for a signed-out OneDrive source", () => {
    const panel = vi.spyOn(onedriveStore, "openPanel").mockImplementation(() => {});
    sourceRemedy({ kind: "onedrive", id: 1 })?.run();
    expect(panel).toHaveBeenCalled();
  });

  it("offers nothing for a device", () => {
    expect(sourceRemedy({ kind: "device", id: "r1" })).toBeNull();
  });
});

describe("sourceNeedsAttention", () => {
  beforeEach(() => {
    collectionStore.webdavServers = [];
    collectionStore.subsonicServers = [];
    onedriveStore.signedIn = true;
  });

  it("flags a WebDAV or Subsonic server missing a password", () => {
    collectionStore.webdavServers = [{ id: 3, needsPassword: true } as never];
    collectionStore.subsonicServers = [{ id: 4, needsPassword: false } as never];
    expect(sourceNeedsAttention({ kind: "webdav", id: 3 })).toBe(true);
    expect(sourceNeedsAttention({ kind: "subsonic", id: 4 })).toBe(false);
  });

  it("flags OneDrive only when signed out", () => {
    expect(sourceNeedsAttention({ kind: "onedrive", id: 1 })).toBe(false);
    onedriveStore.signedIn = false;
    expect(sourceNeedsAttention({ kind: "onedrive", id: 1 })).toBe(true);
  });

  it("does not flag folders or devices", () => {
    expect(sourceNeedsAttention({ kind: "folder", id: 1 })).toBe(false);
    expect(sourceNeedsAttention({ kind: "device", id: "r1" })).toBe(false);
  });
});
