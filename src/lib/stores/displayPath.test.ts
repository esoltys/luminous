import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const ROOT = "/run/user/1000/doc/a1b2/Music Library";
const HOST = "/home/emma/Music Library";

/** The module caches answers for the session, so each test loads a fresh one. */
async function load() {
  vi.resetModules();
  return import("./displayPath.svelte");
}

describe("display paths", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockResolvedValue(HOST);
  });

  it("leaves ordinary paths alone without asking the backend", async () => {
    const { displayPath } = await load();
    for (const path of ["", "/home/emma/a.flac", "C:\\Music\\a.flac", "https://example.com/a"]) {
      expect(displayPath(path)).toBe(path);
    }
    expect(invoke).not.toHaveBeenCalled();
  });

  it("shows everything under a portal document at its host location", async () => {
    const { displayPath, resolveDisplayPath } = await load();
    expect(await resolveDisplayPath(`${ROOT}/Album/a.flac`)).toBe(`${HOST}/Album/a.flac`);
    expect(displayPath(`${ROOT}/b.flac`)).toBe(`${HOST}/b.flac`);
    expect(displayPath(ROOT)).toBe(HOST);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("resolve_display_path", { path: ROOT });
  });

  it("keeps the stored path when the portal gives no host path", async () => {
    invoke.mockResolvedValue(null);
    const { resolveDisplayPath } = await load();
    expect(await resolveDisplayPath(`${ROOT}/a.flac`)).toBe(`${ROOT}/a.flac`);
  });

  it("keeps the stored path when the lookup fails", async () => {
    invoke.mockRejectedValue("boom");
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { resolveDisplayPath } = await load();
    expect(await resolveDisplayPath(ROOT)).toBe(ROOT);
  });

  it("maps typed host locations back to the portal path", async () => {
    const { resolveDisplayPath, storedPath } = await load();
    await resolveDisplayPath(ROOT);
    expect(storedPath(HOST)).toBe(ROOT);
    expect(storedPath(`${HOST}/Sorted`)).toBe(`${ROOT}/Sorted`);
    expect(storedPath(`${HOST} 2`)).toBe(`${HOST} 2`);
  });
});
