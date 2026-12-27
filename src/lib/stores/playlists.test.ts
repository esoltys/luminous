import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Playlist, PlaylistItem, Song } from "../types";
import { mockIpc } from "../testing/mockIpc";
import { ipcFixture } from "../testing/tauriFixtures";

import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { PlaylistsStore, playlistsStore } from "./playlists.svelte";
import { toastStore } from "./toast.svelte";

vi.mock("@tauri-apps/plugin-opener", () => ({
  revealItemInDir: vi.fn().mockResolvedValue(undefined),
}));

describe("PlaylistsStore", () => {
  let eventCallbacks: Record<string, Function> = {};

  const mockPlaylists: Playlist[] = [
    {
      id: 101,
      name: "Favorites",
      track_count: 3,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      is_queue: false,
      kind: "custom",
    },
    {
      id: 102,
      name: "Workout",
      track_count: 5,
      created: 1700000001,
      updated: 1700000001,
      dynamic_enabled: false,
      is_queue: false,
      kind: "custom",
    },
  ];

  const mockTracks: PlaylistItem[] = [
    {
      id: 1,
      playlist_id: 101,
      position: 0,
      item_type: "song",
      uuid: "item-1",
      song: { id: 10, title: "Energy Song", artist: "Artist A", rating: 4, playcount: 5 } as any,
    },
    {
      id: 2,
      playlist_id: 101,
      position: 1,
      item_type: "song",
      uuid: "item-2",
      song: { id: 20, title: "Run Song", artist: "Artist B", rating: 5, playcount: 12 } as any,
    },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    eventCallbacks = {};

    vi.mocked(listen).mockImplementation(async (event: string, callback: any) => {
      eventCallbacks[event] = callback;
      return () => {};
    });

    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
      switch (cmd) {
        case "get_playlists":
          return mockPlaylists;
        case "get_playlist_tracks":
          return mockTracks;
        case "get_all_app_settings":
          return { active_playlist_id: "101" };
        case "validate_playlist_name":
          return { valid: true, reason: null };
        case "create_playlist":
          return {
            id: 103,
            name: args?.name || "New Playlist",
            track_count: 0,
            created_at: "2026-01-03",
          };
        case "undo_playlist":
        case "redo_playlist":
          return true;
        case "deduplicate_playlist":
          return ["item-dup"];
        default:
          return null;
      }
    });
  });

  it("refreshes playlists and selects active playlist", async () => {
    await playlistsStore.refreshPlaylists();
    expect(playlistsStore.playlists).toHaveLength(2);
    expect(playlistsStore.playlists[0].name).toBe("Favorites");

    await playlistsStore.selectPlaylist(101);
    expect(playlistsStore.activePlaylistId).toBe(101);
    expect(playlistsStore.activePlaylistTracks).toHaveLength(2);
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "active_playlist_id",
      value: "101",
    });
  });

  it("marks every loaded row of a song as it fails and as it recovers (#2978)", async () => {
    const song = (id: number) => ({ id, title: `Station ${id}`, unavailable: false }) as Song;
    mockIpc(() => undefined);
    const store = new PlaylistsStore();
    // Startup ends by selecting the Queue, which would replace the rows set below.
    await vi.waitFor(() => expect(store.activePlaylistId).not.toBeNull());
    store.activePlaylistTracks = [10, 20, 10].map((id, i) => ({
      ...mockTracks[0],
      uuid: `item-${i}`,
      song: song(id),
    }));
    const flags = () => store.activePlaylistTracks.map((t) => t.song?.unavailable);

    eventCallbacks["song-availability"]({ payload: { songId: 10, unavailable: true } });
    expect(flags()).toEqual([true, false, true]);
    eventCallbacks["song-availability"]({ payload: { songId: 20, unavailable: true } });
    expect(flags()).toEqual([true, true, true]);
    eventCallbacks["song-availability"]({ payload: { songId: 10, unavailable: false } });
    expect(flags()).toEqual([false, true, false]);
  });

  it("creates a new playlist and selects it", async () => {
    await playlistsStore.createPlaylist("Chill Beats");

    expect(invoke).toHaveBeenCalledWith("create_playlist", { name: "Chill Beats" });
    expect(playlistsStore.activePlaylistId).toBe(103);
  });

  it("creates a new playlist and adds songs to it", async () => {
    await playlistsStore.createPlaylistWithSongs("Rock Anthems", [1, 2, 3]);

    expect(invoke).toHaveBeenCalledWith("create_playlist", { name: "Rock Anthems" });
    expect(invoke).toHaveBeenCalledWith("add_to_playlist", { playlistId: 103, songIds: [1, 2, 3] });
  });

  it("persists population mode and spec together when saving a smart playlist (#120)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_playlists") return mockPlaylists;
      return null;
    });

    await playlistsStore.updatePlaylistSpec(101, "genre:rock", "discover");

    expect(invoke).toHaveBeenCalledWith("set_playlist_dynamic_config", {
      playlistId: 101,
      mode: "discover",
      spec: "genre:rock",
    });
  });

  it("changes a playlist's population mode and re-selects it if active (#120)", async () => {
    playlistsStore.activePlaylistId = 101;

    await playlistsStore.setPlaylistPopulationMode(101, "favourites");

    expect(invoke).toHaveBeenCalledWith("set_playlist_population_mode", {
      playlistId: 101,
      mode: "favourites",
    });
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });
  });

  it("renames a playlist and refreshes playlists list", async () => {
    await playlistsStore.renamePlaylist(101, "Top Favorites");

    expect(invoke).toHaveBeenCalledWith("rename_playlist", { id: 101, name: "Top Favorites" });
    expect(invoke).toHaveBeenCalledWith("get_playlists");
  });

  it("deletes playlist and updates active selection", async () => {
    playlistsStore.activePlaylistId = 101;

    await playlistsStore.deletePlaylist(101);

    expect(invoke).toHaveBeenCalledWith("delete_playlist", { id: 101 });
    expect(playlistsStore.activePlaylistId).toBe(101); // selectPlaylist called with first playlist in list (101)
  });

  it("adds songs to playlist and refreshes tracks if currently active", async () => {
    playlistsStore.activePlaylistId = 101;

    await playlistsStore.addSongsToPlaylist(101, [10, 20, 30]);

    expect(invoke).toHaveBeenCalledWith("add_to_playlist", {
      playlistId: 101,
      songIds: [10, 20, 30],
    });
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });
  });

  it("adds songs to the Queue via addSongsToActiveTarget when nothing custom is pinned", async () => {
    playlistsStore.playlists = [
      {
        id: 101,
        name: "Queue",
        track_count: 0,
        created: 1700000000,
        updated: 1700000000,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 102,
        name: "Favorites",
        track_count: 3,
        created: 1700000001,
        updated: 1700000001,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;

    await playlistsStore.addSongsToActiveTarget([10, 20], "2 songs");

    expect(invoke).toHaveBeenCalledWith("add_songs_to_queue", { songIds: [10, 20] });
    expect(invoke).not.toHaveBeenCalledWith("add_to_playlist", expect.anything());
  });

  it("names the Queue toast by song count when addSongsToActiveTarget gets no name", async () => {
    const show = vi.spyOn(toastStore, "show");
    vi.spyOn(playlistsStore, "addSongsToQueue").mockResolvedValue(undefined);
    playlistsStore.activePlaylistId = null;

    await playlistsStore.addSongsToActiveTarget([10, 20]);

    expect(show).toHaveBeenCalledWith("Added 2 songs to queue");
  });

  it("adds songs to the pinned custom playlist via addSongsToActiveTarget", async () => {
    playlistsStore.playlists = [
      {
        id: 101,
        name: "Queue",
        track_count: 0,
        created: 1700000000,
        updated: 1700000000,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 102,
        name: "Favorites",
        track_count: 3,
        created: 1700000001,
        updated: 1700000001,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = 102;

    await playlistsStore.addSongsToActiveTarget([10, 20], "2 songs");

    expect(invoke).toHaveBeenCalledWith("add_to_playlist", { playlistId: 102, songIds: [10, 20] });
    expect(invoke).not.toHaveBeenCalledWith("add_songs_to_queue", expect.anything());
  });

  it("removes items from playlist and reorders items", async () => {
    playlistsStore.activePlaylistId = 101;

    await playlistsStore.removeItemsFromPlaylist(101, ["item-1"]);
    expect(invoke).toHaveBeenCalledWith("remove_from_playlist", {
      playlistId: 101,
      uuids: ["item-1"],
    });
  });

  it("moves items in front of a row, showing the new order before the backend answers", async () => {
    playlistsStore.activePlaylistId = 101;
    const third = { ...mockTracks[0], uuid: "item-3" };
    playlistsStore.activePlaylistTracks = [mockTracks[0], mockTracks[1], third];
    let shownWhileMoving: string[] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "move_playlist_items") {
        shownWhileMoving = playlistsStore.activePlaylistTracks.map((t) => t.uuid);
      }
      return cmd === "get_playlists" ? mockPlaylists : [];
    });

    await playlistsStore.moveItems(101, ["item-3"], "item-1");

    expect(invoke).toHaveBeenCalledWith("move_playlist_items", {
      playlistId: 101,
      uuids: ["item-3"],
      beforeUuid: "item-1",
    });
    expect(shownWhileMoving).toEqual(["item-3", "item-1", "item-2"]);
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });
  });

  it("clears playlist tracks", async () => {
    playlistsStore.activePlaylistId = 101;
    playlistsStore.activePlaylistTracks = [...mockTracks];

    await playlistsStore.clearPlaylist(101);

    expect(invoke).toHaveBeenCalledWith("clear_playlist", { playlistId: 101 });
    expect(playlistsStore.activePlaylistTracks).toHaveLength(0);
  });

  it("handles undo and redo actions", async () => {
    playlistsStore.activePlaylistId = 101;

    await playlistsStore.undo(101);
    expect(invoke).toHaveBeenCalledWith("undo_playlist", { playlistId: 101 });
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });

    await playlistsStore.redo(101);
    expect(invoke).toHaveBeenCalledWith("redo_playlist", { playlistId: 101 });
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });
  });

  it("imports playlist and selects it", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
      if (cmd === "import_playlist") {
        return {
          id: 104,
          name: "Imported Rocks",
          track_count: 2,
          created: 1700000002,
          dynamic_enabled: false,
          is_queue: false,
          kind: "custom",
        };
      }
      if (cmd === "get_playlists")
        return [
          ...mockPlaylists,
          {
            id: 104,
            name: "Imported Rocks",
            track_count: 2,
            created: 1700000002,
            dynamic_enabled: false,
            is_queue: false,
            kind: "custom",
          },
        ];
      if (cmd === "get_playlist_tracks") return [];
      return null;
    });

    await playlistsStore.importPlaylist("/path/to/imported.m3u8");
    expect(invoke).toHaveBeenCalledWith("import_playlist", { filePath: "/path/to/imported.m3u8" });
    expect(playlistsStore.activePlaylistId).toBe(104);
  });

  it("exports playlist", async () => {
    await playlistsStore.exportPlaylist(101, "/path/to/exported.m3u8", true);
    expect(invoke).toHaveBeenCalledWith("export_playlist", {
      playlistId: 101,
      exportPath: "/path/to/exported.m3u8",
      relative: true,
    });
  });

  it("persists a playlist's sort and refetches its tracks in the new order", async () => {
    playlistsStore.activePlaylistId = 101;
    await playlistsStore.setSort(101, "title", false);
    expect(invoke).toHaveBeenCalledWith("set_playlist_sort", {
      playlistId: 101,
      field: "title",
      asc: false,
    });
    expect(invoke).toHaveBeenCalledWith("get_playlist_tracks", { playlistId: 101 });
  });

  it("sets a size limit and reloads the playlists, so views showing it re-measure", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_playlists" ? mockPlaylists : null,
    );

    await playlistsStore.setSizeLimit(101, 10, "vol-1");

    expect(invoke).toHaveBeenCalledWith("set_playlist_size_limit", {
      playlistId: 101,
      limitBytes: 10,
      deviceId: "vol-1",
    });
    expect(invoke).toHaveBeenCalledWith("get_playlists");
  });

  it("deduplicates playlist items by removing duplicate track entries", async () => {
    playlistsStore.activePlaylistId = 101;
    playlistsStore.activePlaylistTracks = [
      mockTracks[0],
      mockTracks[1],
      { ...mockTracks[0], uuid: "item-dup" },
    ];

    // The backend does the actual dedup and reports which uuids it removed;
    // the store then re-fetches tracks, so model that round trip here rather
    // than just asserting the outbound invoke call.
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
      if (cmd === "deduplicate_playlist") return ["item-dup"];
      if (cmd === "get_playlist_tracks") return [mockTracks[0], mockTracks[1]];
      if (cmd === "get_playlists") return mockPlaylists;
      return null;
    });

    await playlistsStore.deduplicatePlaylist(101);
    expect(invoke).toHaveBeenCalledWith("deduplicate_playlist", { playlistId: 101 });
    expect(playlistsStore.activePlaylistTracks.map((t) => t.uuid)).toEqual(["item-1", "item-2"]);
  });

  it("returns activeCustomPlaylist when the pinned playlist is a custom playlist", async () => {
    playlistsStore.playlists = [
      {
        id: 101,
        name: "Favorites",
        track_count: 3,
        created: 1700000000,
        updated: 1700000000,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
      {
        id: 102,
        name: "80s Rock",
        track_count: 10,
        created: 1700000001,
        updated: 1700000001,
        dynamic_enabled: true,
        is_queue: false,
        kind: "smart",
      },
    ];
    playlistsStore.pinnedPlaylistId = 101;
    expect(playlistsStore.activeCustomPlaylist?.name).toBe("Favorites");

    playlistsStore.pinnedPlaylistId = 102; // auto playlist
    expect(playlistsStore.activeCustomPlaylist).toBeNull();

    playlistsStore.pinnedPlaylistId = null;
    expect(playlistsStore.activeCustomPlaylist).toBeNull();
  });

  it("falls back to the Queue playlist as the default Active playlist when nothing is pinned", async () => {
    playlistsStore.playlists = [
      {
        id: 101,
        name: "Queue",
        track_count: 0,
        created: 1700000000,
        updated: 1700000000,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 102,
        name: "Favorites",
        track_count: 3,
        created: 1700000001,
        updated: 1700000001,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;
    expect(playlistsStore.effectivePinnedPlaylistId).toBe(101);
    expect(playlistsStore.activeCustomPlaylist?.name).toBe("Queue");

    await playlistsStore.pinPlaylist(102);
    expect(playlistsStore.effectivePinnedPlaylistId).toBe(102);
    expect(playlistsStore.activeCustomPlaylist?.name).toBe("Favorites");
  });

  it("does not change pinnedPlaylistId merely from selectPlaylist (viewing)", async () => {
    playlistsStore.playlists = [
      {
        id: 101,
        name: "Favorites",
        track_count: 3,
        created: 1700000000,
        updated: 1700000000,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    playlistsStore.pinnedPlaylistId = null;
    await playlistsStore.selectPlaylist(101);
    expect(playlistsStore.activePlaylistId).toBe(101);
    expect(playlistsStore.pinnedPlaylistId).toBeNull();

    await playlistsStore.pinPlaylist(101);
    expect(playlistsStore.pinnedPlaylistId).toBe(101);
  });

  it("filters out dynamic playlists and queue in customPlaylists", () => {
    playlistsStore.playlists = [
      {
        id: 1,
        name: "Queue",
        track_count: 0,
        created: 1700000000,
        updated: 1700000000,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
      {
        id: 2,
        name: "80s Rock",
        track_count: 10,
        created: 1700000001,
        updated: 1700000001,
        dynamic_enabled: true,
        is_queue: false,
        kind: "smart",
      },
      {
        id: 3,
        name: "Road Trip",
        track_count: 5,
        created: 1700000002,
        updated: 1700000002,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
      {
        id: 4,
        name: "Chill Beats",
        track_count: 8,
        created: 1700000003,
        updated: 1700000003,
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
      },
    ];
    expect(playlistsStore.customPlaylists.map((p) => p.name)).toEqual(["Road Trip", "Chill Beats"]);
  });

  describe("auto-playlist counts debouncing (#1960)", () => {
    /** Lets a new store finish starting up, however many awaits that takes. */
    const settle = () => vi.advanceTimersByTimeAsync(0);

    beforeEach(() => {
      vi.useFakeTimers();
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        switch (cmd) {
          case "get_playlists":
            return [
              {
                id: 1,
                name: "Queue",
                track_count: 0,
                created: 0,
                updated: 0,
                dynamic_enabled: false,
                is_queue: true,
                kind: "queue",
              },
              ...mockPlaylists,
            ];
          case "get_favourite_songs":
            return [{ id: 10 }] as Song[];
          case "get_playlist_tracks":
          case "get_recently_added_songs":
          case "get_most_played_songs":
          case "get_recently_played_songs":
            return [];
          default:
            return null;
        }
      });
    });

    afterEach(() => {
      vi.useRealTimers();
    });

    it("coalesces bursts of song-stats-changed into a single debounced count refresh", async () => {
      const store = new PlaylistsStore();
      await settle();
      vi.mocked(invoke).mockClear();

      expect(eventCallbacks["song-stats-changed"]).toBeDefined();

      // Rapid burst
      eventCallbacks["song-stats-changed"]({ payload: { song_id: 10, loved: 1 } });
      eventCallbacks["song-stats-changed"]({ payload: { song_id: 11, loved: 1 } });
      eventCallbacks["song-stats-changed"]({ payload: { song_id: 12, loved: 1 } });

      expect(invoke).not.toHaveBeenCalledWith("get_favourite_songs");

      await vi.advanceTimersByTimeAsync(300);

      expect(invoke).toHaveBeenCalledWith("get_favourite_songs");
      expect(store.favouritesCount).toBe(1);
    });

    it("refreshes auto-playlist counts when playlists-changed fires", async () => {
      const store = new PlaylistsStore();
      await settle();
      vi.mocked(invoke).mockClear();

      expect(eventCallbacks["playlists-changed"]).toBeDefined();

      eventCallbacks["playlists-changed"]({ payload: [101] });

      expect(invoke).not.toHaveBeenCalledWith("get_favourite_songs");

      await vi.advanceTimersByTimeAsync(300);

      expect(invoke).toHaveBeenCalledWith("get_favourite_songs");
    });

    it("asks the user to settle a playlist file conflict with a persistent toast", async () => {
      const { toastStore } = await import("./toast.svelte");
      toastStore.messages = [];
      new PlaylistsStore();
      await settle();

      eventCallbacks["playlist-file-conflict"]({ payload: { playlistId: 102, name: "Workout" } });

      const toast = toastStore.messages.find((m) => m.text.includes("Workout"));
      expect(toast?.variant).toBe("warning");
      expect(toast?.action?.label).toBe("Choose");
      await vi.advanceTimersByTimeAsync(60_000);
      expect(toastStore.messages).toContain(toast);
    });

    it("announces conflicts that were already there when the window opened", async () => {
      const { toastStore } = await import("./toast.svelte");
      toastStore.messages = [];
      const conflicted = [{ ...mockPlaylists[0], source_path: "/m/a.m3u", source_conflict: true }];
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_playlists") {
          return [...conflicted, ...(ipcFixture("get_playlists", {}) as Playlist[])];
        }
        if (cmd === "get_all_app_settings") return {};
        return [];
      });

      new PlaylistsStore();
      await settle();

      expect(toastStore.messages.some((m) => m.text.includes("Favorites"))).toBe(true);
    });

    it("says when a playlist file couldn't go to the trash and offers its folder", async () => {
      const { toastStore } = await import("./toast.svelte");
      toastStore.messages = [];
      const store = new PlaylistsStore();
      await settle();
      store.playlists = [{ ...mockPlaylists[0], source_path: "Z:/m/Road Trip.m3u" }];
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "delete_playlist") throw "the Recycle Bin is not available on this drive";
        return [];
      });

      await store.deletePlaylist(101);

      const toast = toastStore.messages.find((m) => m.text.includes("Z:/m/Road Trip.m3u"));
      expect(toast?.variant).toBe("error");
      toast?.action?.onClick();
      expect(revealItemInDir).toHaveBeenCalledWith("Z:/m/Road Trip.m3u");
    });

    it("sends the kept side of a conflict to the backend", async () => {
      const store = new PlaylistsStore();
      await settle();

      await store.resolveFileConflict(101, "file");

      expect(invoke).toHaveBeenCalledWith("resolve_playlist_file_conflict", {
        playlistId: 101,
        keep: "file",
      });
    });

    it("closes a conflict's toast once the user keeps a side", async () => {
      const { toastStore } = await import("./toast.svelte");
      toastStore.messages = [];
      const store = new PlaylistsStore();
      await settle();
      eventCallbacks["playlist-file-conflict"]({ payload: { playlistId: 102, name: "Workout" } });
      expect(toastStore.messages.some((m) => m.text.includes("Workout"))).toBe(true);

      await store.resolveFileConflict(102, "luminous");

      expect(toastStore.messages.some((m) => m.text.includes("Workout"))).toBe(false);
    });

    it("refreshes auto-playlist counts when library-changed fires", async () => {
      const store = new PlaylistsStore();
      await settle();
      vi.mocked(invoke).mockClear();

      expect(eventCallbacks["library-changed"]).toBeDefined();

      eventCallbacks["library-changed"]();

      expect(invoke).not.toHaveBeenCalledWith("get_favourite_songs");

      await vi.advanceTimersByTimeAsync(500);

      expect(invoke).toHaveBeenCalledWith("get_favourite_songs");
    });
  });
});
