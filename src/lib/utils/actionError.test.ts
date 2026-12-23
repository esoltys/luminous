import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { showError, userErrorMessage, withFailureToast } from "./actionError";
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
    const show = vi.spyOn(toastStore, "error");
    await queueAlbumAsPlaylist({ album: "Abbey Road" } as AlbumItem);
    expect(show.mock.calls).toEqual([["Couldn't play Abbey Road.", "database is locked"]]);
  });

  it("reports a failed add to the Queue", async () => {
    rejectCommands();
    const show = vi.spyOn(toastStore, "error");
    await addArtistToQueue("Björk");
    expect(show.mock.calls).toEqual([["Couldn't add Björk to the queue.", "database is locked"]]);
  });

  it("names the playlist when adding songs to it fails", async () => {
    rejectCommands();
    const show = vi.spyOn(toastStore, "error");
    vi.spyOn(playlistsStore, "activeCustomPlaylist", "get").mockReturnValue({
      id: 7,
      name: "Road trip",
      is_queue: false,
    } as Playlist);
    await playlistsStore.addSongsToActiveTarget([1], "Come Together");
    expect(show.mock.calls).toEqual([["Couldn't add songs to Road trip.", "database is locked"]]);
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

describe("showError", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockResolvedValue(undefined);
    toastStore.messages = [];
  });
  afterEach(() => {
    vi.restoreAllMocks();
    toastStore.messages = [];
  });

  it("translates an expected failure", () => {
    showError("Couldn't open MusicBrainz Picard.", '{"code":"server_duplicate","name":"Home"}');
    expect(toastStore.messages.map((m) => [m.text, m.detail])).toEqual([
      ["This account on this server is already added as “Home”.", undefined],
    ]);
  });

  it("keeps an unexpected error's text out of the notification but logs it", () => {
    showError("Couldn't save the tags.", new Error("SQLITE_BUSY"));
    expect(toastStore.messages.map((m) => [m.text, m.detail])).toEqual([
      ["Couldn't save the tags.", "SQLITE_BUSY"],
    ]);
    expect(invoke).toHaveBeenCalledWith("log_frontend_error", {
      message: "Couldn't save the tags. SQLITE_BUSY",
    });
  });

  it("treats unknown codes and plain text as unexpected", () => {
    expect(userErrorMessage('{"code":"constructor"}')).toBeNull();
    expect(userErrorMessage('{"code":"nope"}')).toBeNull();
    expect(userErrorMessage("{not json")).toBeNull();
    expect(userErrorMessage("disk full")).toBeNull();
  });
});
