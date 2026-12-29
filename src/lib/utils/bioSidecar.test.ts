import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { toastStore } from "../stores/toast.svelte";
import { openBioFile } from "./bioSidecar";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

describe("openBioFile", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.spyOn(toastStore, "show").mockImplementation(() => 1);
  });

  it("invokes open_artist_bio_file and shows an info toast on success", async () => {
    vi.mocked(invoke).mockResolvedValue("/music/Test Artist/artist.md");

    const ok = await openBioFile("artist", "Test Artist", "Artist bio text");

    expect(ok).toBe(true);
    expect(invoke).toHaveBeenCalledWith("open_artist_bio_file", {
      artist: "Test Artist",
      currentContent: "Artist bio text",
    });
    expect(toastStore.show).toHaveBeenCalledWith("Opened in external editor", "info");
  });

  it("invokes open_album_bio_file and shows an info toast on success", async () => {
    vi.mocked(invoke).mockResolvedValue("/music/Test Artist/Test Album/album.md");

    const ok = await openBioFile("album", "Test Album", "Album description");

    expect(ok).toBe(true);
    expect(invoke).toHaveBeenCalledWith("open_album_bio_file", {
      album: "Test Album",
      currentContent: "Album description",
    });
    expect(toastStore.show).toHaveBeenCalledWith("Opened in external editor", "info");
  });

  it("shows the backend error message as an error toast and returns false on failure", async () => {
    const consoleSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockRejectedValue("No folder on disk belongs to this artist alone.");

    const ok = await openBioFile("artist", "Unknown Artist", "Bio");

    expect(ok).toBe(false);
    expect(toastStore.show).toHaveBeenCalledWith(
      "No folder on disk belongs to this artist alone.",
      "error",
    );
    consoleSpy.mockRestore();
  });
});
