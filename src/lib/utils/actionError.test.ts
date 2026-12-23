import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { withFailureToast } from "./actionError";
import { addArtistToQueue, queueAlbumAsPlaylist } from "./playlist";
import type { AlbumItem, Playlist, Song } from "../types";
import { playerStore } from "../stores/player.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { toastStore } from "../stores/toast.svelte";

describe("withFailureToast", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => {});
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  const rejectCommands = () => vi.mocked(invoke).mockRejectedValue("database is locked");

  it("says nothing when the action succeeds", async () => {
    const show = vi.spyOn(toastStore, "show");
    await withFailureToast("play", "Abbey Road", async () => {});
    expect(show).not.toHaveBeenCalled();
  });

  it("names the item in one error notification when playing an album fails", async () => {
    rejectCommands();
    const show = vi.spyOn(toastStore, "show");
    await queueAlbumAsPlaylist({ album: "Abbey Road" } as AlbumItem);
    expect(show.mock.calls).toEqual([["Couldn't play Abbey Road.", "error"]]);
  });

  it("reports a failed add to the Queue", async () => {
    rejectCommands();
    const show = vi.spyOn(toastStore, "show");
    await addArtistToQueue("Björk");
    expect(show.mock.calls).toEqual([["Couldn't add Björk to the queue.", "error"]]);
  });

  it("names the playlist when adding songs to it fails", async () => {
    rejectCommands();
    const show = vi.spyOn(toastStore, "show");
    vi.spyOn(playlistsStore, "activeCustomPlaylist", "get").mockReturnValue({
      id: 7,
      name: "Road trip",
      is_queue: false,
    } as Playlist);
    await playlistsStore.addSongsToActiveTarget([1], "Come Together");
    expect(show.mock.calls).toEqual([["Couldn't add songs to Road trip.", "error"]]);
  });

  it("notifies once when playSongs already reported the failure", async () => {
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === "play_songs") throw new Error("no output device");
      if (command === "get_songs_by_album") return [{ id: 1 } as Song];
      return undefined;
    });
    vi.spyOn(playlistsStore, "requireQueue").mockResolvedValue({
      id: 1,
      name: "Queue",
    } as Playlist);
    const show = vi.spyOn(toastStore, "show");
    await queueAlbumAsPlaylist({ album: "Abbey Road" } as AlbumItem);
    expect(show.mock.calls).toEqual([["Couldn't start playback.", "error"]]);
  });

  it("reports a missing Queue from playSongs itself", async () => {
    vi.spyOn(playlistsStore, "requireQueue").mockRejectedValue(new Error("no queue"));
    const show = vi.spyOn(toastStore, "show");
    await playerStore.playSongs([1], 0);
    expect(show.mock.calls).toEqual([["Couldn't start playback.", "error"]]);
  });
});
