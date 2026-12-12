import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { CustomCoversStore } from "./customCovers.svelte";
import { toastStore } from "./toast.svelte";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

describe("CustomCoversStore", () => {
  const baseInvoke = vi.mocked(invoke).getMockImplementation();
  let store: CustomCoversStore;
  const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

  beforeEach(async () => {
    vi.clearAllMocks();
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_custom_covers") {
        return [
          { kind: "artist", key: "The War On Drugs", filename: "custom-a.jpg" },
          { kind: "playlist", key: "7", filename: "custom-p.jpg" },
          { kind: "radio_station", key: "UUID-1", filename: "custom-r.jpg" },
        ];
      }
      if (cmd === "get_supported_extensions") {
        return { audio: [], playlists: [], images: ["jpg", "png"] };
      }
      return baseInvoke?.(cmd, args as never) ?? null;
    });
    store = new CustomCoversStore();
    await flush();
  });

  afterEach(() => vi.restoreAllMocks());

  it("finds artist, playlist and station covers, matching names regardless of case", () => {
    expect(store.urlFor({ kind: "artist", key: "the war on drugs" })).toContain("custom-a.jpg");
    expect(store.urlFor({ kind: "playlist", id: 7 })).toContain("custom-p.jpg");
    expect(store.urlFor({ kind: "radio_station", uuid: "uuid-1" })).toContain("custom-r.jpg");
    expect(store.urlFor({ kind: "playlist", id: 8 })).toBeNull();
  });

  it("has no synchronous answer for albums, whose art arrives on the album item", () => {
    expect(store.urlFor({ kind: "album", album_key: "a" })).toBeNull();
  });

  it("opens the picker filtered to the backend's image types, then sets the choice", async () => {
    vi.mocked(open).mockResolvedValueOnce("C:/art/cover.png");
    await store.chooseAndSet({ kind: "playlist", id: 7 });
    expect(open).toHaveBeenCalledWith(
      expect.objectContaining({
        filters: [expect.objectContaining({ extensions: ["jpg", "png"] })],
      }),
    );
    expect(invoke).toHaveBeenCalledWith("set_custom_cover_art", {
      target: { kind: "playlist", id: 7 },
      filePath: "C:/art/cover.png",
    });
  });

  it("does nothing when the picker is dismissed", async () => {
    vi.mocked(open).mockResolvedValueOnce(null);
    await store.chooseAndSet({ kind: "playlist", id: 7 });
    expect(invoke).not.toHaveBeenCalledWith("set_custom_cover_art", expect.anything());
  });

  it("tells the user when the backend rejects an image", async () => {
    const show = vi.spyOn(toastStore, "show");
    vi.mocked(invoke).mockRejectedValueOnce("not a supported image");
    const ok = await store.set({ kind: "playlist", id: 7 }, "C:/art/bad.png");
    expect(ok).toBe(false);
    expect(show).toHaveBeenCalledWith(expect.stringContaining("not a supported image"), "error");
  });
});
