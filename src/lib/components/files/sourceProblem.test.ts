import { describe, it, expect, vi, beforeEach } from "vitest";
import { sourceRemedy } from "./sourceProblem";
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
