import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { collectionStore } from "../stores/collection.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { mockIpc } from "../testing/mockIpc";
import type { SubsonicServer, WebDavServer } from "../types";
import { syncRemoteServer } from "./remoteSync";

const webdavServer = {
  id: 1,
  name: "Attic",
} as WebDavServer;

const subsonicServer = {
  id: 7,
  name: "Navidrome",
} as SubsonicServer;

describe("syncRemoteServer", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockClear();
    vi.spyOn(collectionStore, "refreshWebDavServers").mockResolvedValue();
    vi.spyOn(collectionStore, "refreshSubsonicServers").mockResolvedValue();
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  it("syncs a WebDAV server, completes its task, and refreshes without connection probes", async () => {
    const completeSpy = vi.spyOn(tasksStore, "completeTask");
    mockIpc((cmd) => {
      if (cmd === "sync_webdav_server") return { added: 2, updated: 1, removed: 0, errors: 0 };
      return undefined;
    });

    const result = await syncRemoteServer("webdav", webdavServer);

    expect(result.status).toBe("ok");
    expect(result.message).toContain("2");
    expect(invoke).toHaveBeenCalledWith("sync_webdav_server", { id: 1 });
    expect(invoke).not.toHaveBeenCalledWith("check_webdav_connection", expect.anything());
    expect(completeSpy).toHaveBeenCalledWith("webdav-sync-1", expect.stringContaining("Attic"));
    expect(collectionStore.refreshWebDavServers).toHaveBeenCalledOnce();
  });

  it("returns already-running and clears the WebDAV task on sync-in-progress", async () => {
    const clearSpy = vi.spyOn(tasksStore, "clearTask");
    mockIpc((cmd) => {
      if (cmd === "sync_webdav_server") throw "sync-in-progress";
      return undefined;
    });

    const result = await syncRemoteServer("webdav", webdavServer);

    expect(result.status).toBe("already-running");
    expect(result.message).toContain("Attic");
    expect(clearSpy).toHaveBeenCalledWith("webdav-sync-1");
    expect(collectionStore.refreshWebDavServers).toHaveBeenCalledOnce();
  });

  it("returns error and fails the WebDAV task when sync rejects", async () => {
    const failSpy = vi.spyOn(tasksStore, "failTask");
    mockIpc((cmd) => {
      if (cmd === "sync_webdav_server") throw new Error("network down");
      return undefined;
    });

    const result = await syncRemoteServer("webdav", webdavServer);

    expect(result).toEqual({ status: "error", message: "network down" });
    expect(failSpy).toHaveBeenCalledWith("webdav-sync-1", "network down");
    expect(collectionStore.refreshWebDavServers).toHaveBeenCalledOnce();
  });

  it("syncs a Subsonic server and refreshes without connection probes", async () => {
    mockIpc((cmd) => {
      if (cmd === "sync_subsonic_server") return { added: 3, updated: 0, removed: 0, errors: 0 };
      return undefined;
    });

    const result = await syncRemoteServer("subsonic", subsonicServer);

    expect(result.status).toBe("ok");
    expect(result.message).toContain("Navidrome");
    expect(invoke).toHaveBeenCalledWith("sync_subsonic_server", { id: 7 });
    expect(invoke).not.toHaveBeenCalledWith("check_subsonic_connection", expect.anything());
    expect(collectionStore.refreshSubsonicServers).toHaveBeenCalledOnce();
  });

  it("returns error for a failed Subsonic sync", async () => {
    mockIpc((cmd) => {
      if (cmd === "sync_subsonic_server") throw new Error("auth failed");
      return undefined;
    });

    const result = await syncRemoteServer("subsonic", subsonicServer);

    expect(result.status).toBe("error");
    expect(result.message).toContain("Navidrome");
    expect(result.message).toContain("auth failed");
    expect(collectionStore.refreshSubsonicServers).toHaveBeenCalledOnce();
  });

  it("returns already-running for a Subsonic sync-in-progress error", async () => {
    mockIpc((cmd) => {
      if (cmd === "sync_subsonic_server") throw new Error("sync-in-progress");
      return undefined;
    });

    const result = await syncRemoteServer("subsonic", subsonicServer);

    expect(result.status).toBe("already-running");
    expect(result.message).toContain("Navidrome");
    expect(collectionStore.refreshSubsonicServers).toHaveBeenCalledOnce();
  });
});
