import "@testing-library/jest-dom";
import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import SongContextMenu from "./SongContextMenu.svelte";
import { picardStore } from "../stores/picard.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { toastStore } from "../stores/toast.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { Song, Playlist } from "../types";

describe("SongContextMenu.svelte", () => {
  const baseSong: Omit<Song, "id" | "source"> = {
    filetype: "FLAC",
    title: "Paranoid Android",
    artist: "Radiohead",
    album: "OK Computer",
    art_embedded: false,
    art_unset: false,
    compilation: false,
    beginning_nanosec: 0,
    end_nanosec: 0,
    rating: 5,
    playcount: 42,
    skipcount: 1,
    length_nanosec: 387_000_000_000,
    added: 1_700_000_000,
    year: 1997,
    unavailable: false,
    loved: 0,
    is_instrumental: false,
    not_included: false,
    isLive: false,

    bpm_detected: false,

    key_detected: false,
  };

  const localSong: Song = { ...baseSong, id: 1, source: "local_file" };
  const webdavSong: Song = { ...baseSong, id: 2, source: "web_dav" };

  beforeEach(() => {
    picardStore.path = "/usr/bin/picard";
  });

  describe("View in Files", () => {
    const target = {
      source: { kind: "folder", id: 1 },
      path: ["Radiohead", "OK Computer"],
      selectedName: "02 Paranoid Android.flac",
      exact: true,
    };

    function locateReturns(result: unknown) {
      vi.mocked(invoke).mockImplementation(async (cmd: string) =>
        cmd === "locate_song_in_files" ? result : null,
      );
    }

    it("opens the song's place in Files", async () => {
      locateReturns(target);
      const openInFiles = vi.spyOn(navigationStore, "openInFiles").mockImplementation(() => {});
      const onClose = vi.fn();
      render(SongContextMenu, {
        x: 0,
        y: 0,
        song: localSong,
        onPlay: () => {},
        onGoToAlbum: () => {},
        onClose,
      });

      await fireEvent.click(await screen.findByText("View in Files"));
      expect(invoke).toHaveBeenCalledWith("locate_song_in_files", { songId: 1 });
      expect(openInFiles).toHaveBeenCalledWith(target);
      expect(onClose).toHaveBeenCalled();
      openInFiles.mockRestore();
    });

    it("sits right after Go to Album", async () => {
      locateReturns(target);
      render(SongContextMenu, {
        x: 0,
        y: 0,
        song: localSong,
        onPlay: () => {},
        onGoToAlbum: () => {},
        onClose: () => {},
      });
      await screen.findByText("View in Files");

      const labels = screen.getAllByRole("menuitem").map((item) => item.textContent?.trim());
      expect(labels[labels.indexOf("Go to album") + 1]).toBe("View in Files");
    });

    it("is hidden for a song with no place in Files", async () => {
      locateReturns(null);
      render(SongContextMenu, { x: 0, y: 0, song: localSong, onPlay: () => {}, onClose: () => {} });
      await waitFor(() =>
        expect(invoke).toHaveBeenCalledWith("locate_song_in_files", { songId: 1 }),
      );
      expect(screen.queryByText("View in Files")).not.toBeInTheDocument();
    });

    it("isn't offered for several songs", () => {
      locateReturns(target);
      render(SongContextMenu, {
        x: 0,
        y: 0,
        song: localSong,
        selectedCount: 2,
        selectedSongIds: [1, 2],
        onPlay: () => {},
        onClose: () => {},
      });
      expect(invoke).not.toHaveBeenCalledWith("locate_song_in_files", expect.anything());
    });
  });

  it("says what disliking a song changes (#3337)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "set_song_loved" ? -1 : null,
    );
    const show = vi.spyOn(toastStore, "show");
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: { ...localSong },
      onPlay: () => {},
      onClose: () => {},
    });

    await fireEvent.click(await screen.findByText("Dislike song"));

    await waitFor(() =>
      expect(show).toHaveBeenCalledWith(
        "Disliked Paranoid Android. Auto-playlists, song radio and mixes will skip it.",
      ),
    );
    show.mockRestore();
  });

  it("enables Open in Picard for a local song", async () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const item = await screen.findByText("Open in Picard");
    expect(item.closest("button")).not.toBeDisabled();
  });

  it("disables Open in Picard for a single WebDAV song, with a tooltip", async () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: webdavSong,
      onPlay: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const item = await screen.findByText("Open in Picard");
    const button = item.closest("button");
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute(
      "title",
      "Open in Picard isn't available for songs on a remote server",
    );
  });

  it("disables Open in Picard for a song synced from an OpenSubsonic server", async () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: { ...baseSong, id: 3, source: "subsonic" },
      onPlay: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const item = await screen.findByText("Open in Picard");
    expect(item.closest("button")).toBeDisabled();
  });

  it("disables Open in Picard when every selected song is WebDAV", async () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: webdavSong,
      selectedCount: 2,
      selectedSongIds: [2, 3],
      selectedSongs: [webdavSong, { ...webdavSong, id: 3 }],
      onPlay: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const item = await screen.findByText("Open in Picard");
    expect(item.closest("button")).toBeDisabled();
  });

  it("keeps Open in Picard enabled for a mixed local + WebDAV selection", async () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 2,
      selectedSongIds: [1, 2],
      selectedSongs: [localSong, webdavSong],
      onPlay: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const item = await screen.findByText("Open in Picard");
    expect(item.closest("button")).not.toBeDisabled();
  });

  it("disables Open in Picard when Picard itself isn't found, regardless of source", async () => {
    picardStore.path = null;
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const item = await screen.findByText("Open in Picard");
    const button = item.closest("button");
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute(
      "title",
      "MusicBrainz Picard not found. Install it from picard.musicbrainz.org, or set a custom path in settings.",
    );
  });

  it("renders Add to Playlist and opens submenu listing custom playlists", async () => {
    playlistsStore.playlists = [
      {
        id: 10,
        name: "Queue",
        track_count: 0,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 20,
        name: "Indie Pop",
        track_count: 5,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
      {
        id: 30,
        name: "Heavy Metal",
        track_count: 12,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose: () => {},
    });

    const addToPlaylistBtn = await screen.findByText("Add to playlist");
    expect(addToPlaylistBtn).toBeInTheDocument();

    await fireEvent.click(addToPlaylistBtn);

    expect(await screen.findByText("Indie Pop")).toBeInTheDocument();
    expect(await screen.findByText("Heavy Metal")).toBeInTheDocument();
    expect(await screen.findByText("New playlist…")).toBeInTheDocument();
  });

  it("adds song directly to a non-active custom playlist", async () => {
    const addSongsSpy = vi.spyOn(playlistsStore, "addSongsToPlaylist").mockResolvedValue();
    const onClose = vi.fn();

    playlistsStore.playlists = [
      {
        id: 10,
        name: "Queue",
        track_count: 0,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 20,
        name: "Active Playlist",
        track_count: 5,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
      {
        id: 30,
        name: "Target Playlist",
        track_count: 12,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = 20;

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose,
    });

    const addToPlaylistBtn = await screen.findByText("Add to playlist");
    await fireEvent.click(addToPlaylistBtn);

    const targetPlBtn = await screen.findByText("Target Playlist");
    await fireEvent.click(targetPlBtn);

    expect(addSongsSpy).toHaveBeenCalledWith(30, [1]);
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("marks active custom playlist with an Active badge", async () => {
    playlistsStore.playlists = [
      {
        id: 10,
        name: "Queue",
        track_count: 0,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 20,
        name: "Road Trip",
        track_count: 5,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = 20;

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose: () => {},
    });

    const addToPlaylistBtn = await screen.findByText("Add to playlist");
    await fireEvent.click(addToPlaylistBtn);

    expect(await screen.findByText("Active")).toBeInTheDocument();
  });

  it("displays No custom playlists when user has no custom playlists", async () => {
    playlistsStore.playlists = [
      {
        id: 10,
        name: "Queue",
        track_count: 0,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 20,
        name: "Rock Genre",
        track_count: 5,
        created: 0,
        updated: 0,
        dynamic_enabled: true,
        is_queue: false,
        kind: "smart",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose: () => {},
    });

    const addToPlaylistBtn = await screen.findByText("Add to playlist");
    await fireEvent.click(addToPlaylistBtn);

    expect(await screen.findByText("No custom playlists")).toBeInTheDocument();
    expect(await screen.findByText("New playlist…")).toBeInTheDocument();
  });

  it("adds multiple selected songs directly to a custom playlist", async () => {
    const addSongsSpy = vi.spyOn(playlistsStore, "addSongsToPlaylist").mockResolvedValue();
    const onClose = vi.fn();

    playlistsStore.playlists = [
      {
        id: 10,
        name: "Queue",
        track_count: 0,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 20,
        name: "Favorites",
        track_count: 2,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 3,
      selectedSongIds: [1, 2, 3],
      onPlay: () => {},
      onClose,
    });

    const addToPlaylistBtn = await screen.findByText("Add to playlist");
    await fireEvent.click(addToPlaylistBtn);

    const favPlBtn = await screen.findByText("Favorites");
    await fireEvent.click(favPlBtn);

    expect(addSongsSpy).toHaveBeenCalledWith(20, [1, 2, 3]);
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("creates new playlist and adds song via New Playlist modal", async () => {
    const createPlaylistSpy = vi.spyOn(playlistsStore, "createPlaylist").mockResolvedValue({
      id: 99,
      name: "Chill Sunset",
      track_count: 0,
      created: 0,
      updated: 0,
      dynamic_enabled: false,
      is_queue: false,
      kind: "custom",
    });
    const addSongsSpy = vi.spyOn(playlistsStore, "addSongsToPlaylist").mockResolvedValue();
    const onClose = vi.fn();

    playlistsStore.playlists = [
      {
        id: 10,
        name: "Queue",
        track_count: 0,
        created: 0,
        updated: 0,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose,
    });

    const addToPlaylistBtn = await screen.findByText("Add to playlist");
    await fireEvent.click(addToPlaylistBtn);

    const newPlBtn = await screen.findByText("New playlist…");
    await fireEvent.click(newPlBtn);

    const input = await screen.findByLabelText("Enter a name for the new playlist:");
    await fireEvent.input(input, { target: { value: "Chill Sunset" } });

    const createBtn = await screen.findByRole("button", { name: "Create" });
    await fireEvent.click(createBtn);

    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(createPlaylistSpy).toHaveBeenCalledWith("Chill Sunset");
    expect(addSongsSpy).toHaveBeenCalledWith(99, [1]);
  });

  it("displays 'Include in stats' and un-excludes album when song belongs to excluded album", async () => {
    let exclusions: [string, string][] = [["album", "OK Computer"]];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      const a = args as { entityType: string; entityKey: string; excluded: boolean } | undefined;
      if (cmd === "set_stats_excluded" && a) {
        if (a.excluded) exclusions = [[a.entityType, a.entityKey]];
        else exclusions = [];
      }
      if (cmd === "get_stats_exclusions") return exclusions;
      return [];
    });
    await statsExclusionsStore.refresh();

    const onClose = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose,
    });

    const item = await screen.findByText("Include in stats");
    expect(item).toBeInTheDocument();

    await fireEvent.click(item);
    expect(invoke).toHaveBeenCalledWith("set_stats_excluded", {
      entityType: "album",
      entityKey: "OK Computer",
      excluded: false,
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("displays 'Include in stats' and un-excludes artist when song belongs to excluded artist", async () => {
    let exclusions: [string, string][] = [["artist", "Radiohead"]];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      const a = args as { entityType: string; entityKey: string; excluded: boolean } | undefined;
      if (cmd === "set_stats_excluded" && a) {
        if (a.excluded) exclusions = [[a.entityType, a.entityKey]];
        else exclusions = [];
      }
      if (cmd === "get_stats_exclusions") return exclusions;
      return [];
    });
    await statsExclusionsStore.refresh();

    const onClose = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      onPlay: () => {},
      onClose,
    });

    const item = await screen.findByText("Include in stats");
    expect(item).toBeInTheDocument();

    await fireEvent.click(item);
    expect(invoke).toHaveBeenCalledWith("set_stats_excluded", {
      entityType: "artist",
      entityKey: "Radiohead",
      excluded: false,
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("toggles favourite from context menu", async () => {
    vi.mocked(invoke).mockResolvedValue(1);
    const onClose = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: { ...localSong, loved: 0 },
      onPlay: () => {},
      onClose,
    });

    const item = await screen.findByText("Add to favourites");
    expect(item).toBeInTheDocument();

    await fireEvent.click(item);
    expect(invoke).toHaveBeenCalledWith("set_song_loved", {
      songId: 1,
      loved: 1,
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("toggles dislike from context menu", async () => {
    vi.mocked(invoke).mockResolvedValue(-1);
    const onClose = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: { ...localSong, loved: 0 },
      onPlay: () => {},
      onClose,
    });

    const item = await screen.findByText("Dislike song");
    expect(item).toBeInTheDocument();

    await fireEvent.click(item);
    expect(invoke).toHaveBeenCalledWith("set_song_loved", {
      songId: 1,
      loved: -1,
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("shows remove favourite and clear dislike when appropriate", async () => {
    const { unmount } = render(SongContextMenu, {
      x: 0,
      y: 0,
      song: { ...localSong, loved: 1 },
      onPlay: () => {},
      onClose: () => {},
    });

    expect(await screen.findByText("Remove from favourites")).toBeInTheDocument();
    unmount();

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: { ...localSong, loved: -1 },
      onPlay: () => {},
      onClose: () => {},
    });

    expect(await screen.findByText("Clear dislike")).toBeInTheDocument();
  });

  it("shows Start Song Radio for single song and starts radio on click", async () => {
    const onClose = vi.fn();
    vi.mocked(invoke).mockResolvedValueOnce({
      songIds: [1, 2],
      contextName: "Song 1 Radio",
      seedTitle: "Song 1",
      songCount: 2,
    });

    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 1,
      onPlay: () => {},
      onClose,
    });

    const item = await screen.findByText("Start song radio");
    expect(item).toBeInTheDocument();

    await fireEvent.click(item);
    expect(invoke).toHaveBeenCalledWith("start_radio", {
      seed: { type: "song", songId: 1 },
      limit: null,
    });
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("does not show Start Song Radio when multiple songs are selected", () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 2,
      onPlay: () => {},
      onClose: () => {},
    });

    expect(screen.queryByText("Start song radio")).toBeNull();
  });

  it("renders Edit tags for single song when onEditTags is provided", async () => {
    const onEditTags = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 1,
      onPlay: () => {},
      onEditTags,
      onClose: () => {},
    });

    const item = await screen.findByText("Edit tags…");
    await fireEvent.click(item);
    expect(onEditTags).toHaveBeenCalled();
  });

  it("does not render Edit tags when multiple songs are selected and only onEditTags is provided", () => {
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 2,
      onPlay: () => {},
      onEditTags: () => {},
      onClose: () => {},
    });

    expect(screen.queryByText("Edit tags…")).toBeNull();
  });

  it("renders Edit tags and triggers onEditBatchTags when multiple songs are selected and onEditBatchTags is provided", async () => {
    const onEditBatchTags = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: localSong,
      selectedCount: 2,
      onPlay: () => {},
      onEditBatchTags,
      onClose: () => {},
    });

    const item = await screen.findByText("Edit tags…");
    await fireEvent.click(item);
    expect(onEditBatchTags).toHaveBeenCalled();
  });

  it("renders Reject Online Lyrics when song has online lyrics source and invokes reject_song_lyrics", async () => {
    const songWithOnlineLyrics = { ...localSong, lyrics_source: "lrclib" as const };
    const onClose = vi.fn();
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: songWithOnlineLyrics,
      selectedCount: 1,
      onPlay: () => {},
      onClose,
    });

    const item = await screen.findByText("Reject online lyrics");
    await fireEvent.click(item);

    expect(invoke).toHaveBeenCalledWith("reject_song_lyrics", { songId: songWithOnlineLyrics.id });
    expect(onClose).toHaveBeenCalled();
  });

  it("orders menu items into Playback, Rating & Curation, Navigation & Sharing, and Tags & Files groups", () => {
    const songWithOnlineLyrics = { ...localSong, lyrics_source: "lrclib" as const };
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: songWithOnlineLyrics,
      selectedCount: 1,
      onPlay: () => {},
      onGoToArtist: () => {},
      onGoToAlbum: () => {},
      onEditTags: () => {},
      onOpenInPicard: () => {},
      onClose: () => {},
    });

    const menu = screen.getByRole("menu");
    const labels = Array.from(menu.querySelectorAll('[role="menuitem"]')).map((el) =>
      el.textContent?.trim(),
    );
    const indexOf = (text: string) => {
      const idx = labels.findIndex((l) => l?.includes(text));
      expect(idx, `Expected menu item "${text}"`).toBeGreaterThanOrEqual(0);
      return idx;
    };

    // Group 1 (Playback & Destinations) before Group 2 (Rating & Curation)
    expect(indexOf("Start song radio")).toBeLessThan(indexOf("Add to favourites"));
    expect(indexOf("Add to playlist")).toBeLessThan(indexOf("Pin to home"));
    expect(indexOf("Pin to home")).toBeLessThan(indexOf("Leave out of auto-playlists and mixes"));
    expect(indexOf("Leave out of auto-playlists and mixes")).toBeLessThan(
      indexOf("Don't include in stats"),
    );

    // Group 2 before Group 3 (Navigation & Sharing)
    expect(indexOf("Don't include in stats")).toBeLessThan(indexOf("Go to artist"));
    expect(indexOf("Go to artist")).toBeLessThan(indexOf("Go to album"));
    expect(indexOf("Go to album")).toBeLessThan(indexOf("Share card"));

    // Group 3 before Group 4 (Tags, Files & Verification)
    expect(indexOf("Share card")).toBeLessThan(indexOf("Edit tags…"));
    expect(indexOf("Edit tags…")).toBeLessThan(indexOf("Open in Picard"));
    expect(indexOf("Open in Picard")).toBeLessThan(indexOf("Check audio quality"));
    expect(indexOf("Check audio quality")).toBeLessThan(indexOf("Reject online lyrics"));
  });

  it("omits empty-group dividers when navigation and tag/file sections are hidden", () => {
    const remoteSong: Song = {
      ...webdavSong,
      filetype: "MP3",
      artist: "",
      album: "",
    };
    render(SongContextMenu, {
      x: 0,
      y: 0,
      song: remoteSong,
      selectedCount: 2,
      onPlay: () => {},
      showViewInFiles: false,
      onClose: () => {},
    });

    const menu = screen.getByRole("menu");
    const children = Array.from(menu.children);
    // Only the divider between Playback & Destinations and Rating & Curation should exist;
    // no trailing or adjacent dividers.
    const isDivider = (el: Element) => el.classList.contains("border-t");
    const dividers = children.filter(isDivider);
    expect(dividers).toHaveLength(1);
    expect(isDivider(children.at(-1)!)).toBe(false);
  });
});
