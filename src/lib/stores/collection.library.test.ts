import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
  })),
}));

import {
  ALBUM_TAG_SAVE_TASK_ID,
  collectionStore,
  resolveScanLibraryName,
  getScanPhaseLabel,
} from "./collection.svelte";
import { getDirectoryDisplayName } from "../utils/pathUtils";
import { tasksStore } from "./tasks.svelte";
import { toastStore } from "./toast.svelte";
import { i18n } from "./i18n.svelte";

describe("CollectionStore - directories, scanning, and library stats", () => {
  let eventCallbacks: Record<string, Function> = {};

  beforeEach(() => {
    vi.clearAllMocks();
    eventCallbacks = {};

    vi.mocked(listen).mockImplementation(async (event: string, callback: any) => {
      eventCallbacks[event] = callback;
      return () => {};
    });

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "geometry_capture_supported":
          return true;
        case "get_directories":
          return [{ id: 1, path: "/music/rock", created_at: "2026-01-01" }];
        case "list_webdav_servers":
          return [
            {
              id: 5,
              name: "WebDAV Test",
              url: "http://127.0.0.1:8080",
              remotePath: "/Music/BandCamp/",
              enabled: true,
              syncStatus: "idle",
              createdAt: 0,
            },
          ];
        case "list_subsonic_servers":
          return [
            {
              id: 3,
              name: "Home Navidrome",
              url: "https://music.example.com",
              username: "me",
              enabled: true,
              syncStatus: "idle",
              createdAt: 0,
              autoSyncEnabled: false,
              syncIntervalMinutes: 60,
              reportPlays: true,
              nickname: "Navidrome",
              icon: "server",
              color: "#ff0000",
              extensions: [],
            },
          ];
        case "get_library_stats":
          return {
            total_songs: 10,
            total_artists: 2,
            total_albums: 2,
            total_duration_nanosec: 30000000000,
            total_filesize_bytes: 50000000,
          };
        case "get_library_snapshot":
          return {
            songs: [
              {
                id: 1,
                title: "Rock Track 1",
                artist: "Rock Band",
                album: "Rock Album",
                filetype: "MP3",
              },
              {
                id: 2,
                title: "Jazz Track 1",
                artist: "Jazz Quartet",
                album: "Jazz Album",
                filetype: "FLAC",
              },
              {
                id: 3,
                title: "Vorbis Track",
                artist: "Indie Group",
                album: "Indie Album",
                filetype: "OGG_VORBIS",
              },
            ],
            albums: [
              { album: "Rock Album", artist: "Rock Band", song_count: 5, year: 2020 },
              { album: "Jazz Album", artist: "Jazz Quartet", song_count: 5, year: 2021 },
            ],
            artists: [
              { name: "Rock Band", album_count: 1, song_count: 5 },
              { name: "Jazz Quartet", album_count: 1, song_count: 5 },
            ],
          };
        case "get_all_app_settings":
          return {};
        default:
          return null;
      }
    });
  });

  it("refreshes directories, stats, and library upon refresh calls", async () => {
    await collectionStore.refreshDirectories();
    expect(collectionStore.directories).toHaveLength(1);
    expect(collectionStore.directories[0].path).toBe("/music/rock");

    await collectionStore.refreshStats();
    expect(collectionStore.stats.total_songs).toBe(10);

    await collectionStore.refreshLibrary();
    expect(collectionStore.songs).toHaveLength(3);
    expect(collectionStore.albums).toHaveLength(2);
    expect(collectionStore.artists).toHaveLength(2);
  });

  it("rescanSongs rescans, reloads the library, then bumps the cover-art version (#1755)", async () => {
    const before = collectionStore.coverArtVersion;
    await collectionStore.rescanSongs([10, 11]);

    const calls = vi.mocked(invoke).mock.calls.map(([cmd]) => cmd);
    expect(invoke).toHaveBeenCalledWith("rescan_songs", { songIds: [10, 11] });
    expect(calls.indexOf("rescan_songs")).toBeLessThan(calls.indexOf("get_library_snapshot"));
    expect(collectionStore.songs).toHaveLength(3);
    expect(collectionStore.coverArtVersion).toBe(before + 1);
  });

  it("rescanSongs with no songs only reloads the library", async () => {
    await collectionStore.rescanSongs([]);
    expect(invoke).not.toHaveBeenCalledWith("rescan_songs", expect.anything());
    expect(invoke).toHaveBeenCalledWith("get_library_snapshot", { limit: 2000, offset: 0 });
  });

  it("resolves a WebDAV server as the Library badge for a song's credentialed URL (#682)", async () => {
    await collectionStore.refreshWebDavServers();

    const badge = collectionStore.getDirectoryForPath(
      "http://test:test@127.0.0.1:8080/Music/BandCamp/Somniacs%20%26%20Crows%20Labyrinth/track.mp3",
    );

    expect(badge).toBeDefined();
    expect(badge?.nickname).toBe("WebDAV Test");
    expect(badge?.icon).toBe("cloud");
    // Negative id keeps it from colliding with a real watched-directory id.
    expect(badge?.id).toBe(-5);
  });

  it("resolves a WebDAV server when URL has percent-encoded spaces and server has raw spaces (#1804)", async () => {
    collectionStore.webdavServers = [
      {
        id: 7,
        name: "Files.fm",
        url: "https://webdav.files.fm/",
        remotePath: "/Remote Library",
        nickname: "Files.fm Nick",
        icon: "broadcast",
        color: "#ef4444",
        enabled: true,
        syncStatus: "idle",
        createdAt: 0,
        autoSyncEnabled: false,
        syncIntervalMinutes: 60,
      },
    ];

    const badge = collectionStore.getDirectoryForPath(
      "https://webdav.files.fm/Remote%20Library/01%20Tell%20Me%20(U%20Want%20It).mp3",
    );

    expect(badge).toBeDefined();
    expect(badge?.id).toBe(-7);
    expect(badge?.nickname).toBe("Files.fm Nick");
    expect(badge?.icon).toBe("broadcast");
    expect(badge?.color).toBe("#ef4444");
    expect(badge?.is_available).toBe(true);
  });

  it("selects the longest matching WebDAV server prefix", async () => {
    collectionStore.webdavServers = [
      {
        id: 1,
        name: "Root Server",
        url: "https://webdav.files.fm",
        remotePath: "/",
        enabled: true,
        syncStatus: "idle",
        createdAt: 0,
        autoSyncEnabled: false,
        syncIntervalMinutes: 60,
      },
      {
        id: 2,
        name: "Music Server",
        url: "https://webdav.files.fm",
        remotePath: "/Music/HiRes",
        enabled: true,
        syncStatus: "idle",
        createdAt: 0,
        autoSyncEnabled: false,
        syncIntervalMinutes: 60,
      },
    ];

    const badge = collectionStore.getDirectoryForPath(
      "https://webdav.files.fm/Music/HiRes/song.flac",
    );

    expect(badge?.id).toBe(-2);
    expect(badge?.nickname).toBe("Music Server");
  });

  it("returns undefined for a path matching neither a directory nor a WebDAV server", async () => {
    await collectionStore.refreshWebDavServers();
    expect(
      collectionStore.getDirectoryForPath("http://example.com/other/track.mp3"),
    ).toBeUndefined();
  });

  it("resolves an OpenSubsonic server as the Library badge for a subsonic:// path (#1164)", async () => {
    await collectionStore.refreshSubsonicServers();

    const badge = collectionStore.getDirectoryForPath("subsonic://3/tr-abc123");

    expect(badge).toBeDefined();
    expect(badge?.nickname).toBe("Navidrome");
    expect(badge?.icon).toBe("server");
    expect(badge?.color).toBe("#ff0000");
    // Offset past WebDAV's negative ids so the two can't collide.
    expect(badge?.id).toBe(-1_000_003);
    expect(badge?.is_available).toBe(true);
  });

  it("returns undefined for a subsonic:// path whose server is gone or malformed", async () => {
    await collectionStore.refreshSubsonicServers();
    expect(collectionStore.getDirectoryForPath("subsonic://99/tr-abc123")).toBeUndefined();
    expect(collectionStore.getDirectoryForPath("subsonic://abc/tr-abc123")).toBeUndefined();
  });

  it("invokes backend on addDirectory and removeDirectory", async () => {
    await collectionStore.addDirectory("/music/pop");
    expect(invoke).toHaveBeenCalledWith("add_directory", { path: "/music/pop" });
    expect(invoke).toHaveBeenCalledWith("get_directories");

    await collectionStore.removeDirectory("/music/pop");
    expect(invoke).toHaveBeenCalledWith("remove_directory", { path: "/music/pop" });
  });

  it("handles directory scanning and scan-progress event with force option", async () => {
    // The store's constructor already called its private init() once at
    // module-import time (before this describe's beforeEach reconfigured the
    // `listen` mock to capture callbacks), so eventCallbacks["scan-progress"]
    // wouldn't otherwise be populated. Re-run init() under this test's mocks
    // to register the listener where we can actually capture and drive it.
    await (collectionStore as any).init();
    expect(eventCallbacks["scan-progress"]).toBeDefined();

    vi.mocked(invoke).mockResolvedValueOnce(undefined as any);
    await collectionStore.startScan(true);
    expect(collectionStore.isScanning).toBe(true);
    expect(invoke).toHaveBeenCalledWith("scan_directories", { force: true, reason: "manual" });

    eventCallbacks["scan-progress"]({
      payload: {
        phase: "reading_tags",
        current_path: "song.mp3",
        scanned: 5,
        total: 10,
        directory_name: "Fast SSD",
        directory_id: 1,
      },
    });
    expect(collectionStore.scanProgress?.scanned).toBe(5);
    expect(collectionStore.isScanning).toBe(true);
    const activeTask = tasksStore.tasks.find((t) => t.id === "library-scan");
    expect(activeTask).toBeDefined();
    expect(activeTask?.label).toBe("Fast SSD: reading tags");
    expect(activeTask?.contextName).toBe("Fast SSD");

    // Phase: resolving artwork
    eventCallbacks["scan-progress"]({
      payload: {
        phase: "resolving_artwork",
        current_path: "Cover art: Album",
        scanned: 8,
        total: 10,
        directory_name: "Fast SSD",
        directory_id: 1,
      },
    });
    expect(activeTask?.label).toBe("Fast SSD: resolving artwork");

    // Phase: checking missing songs
    eventCallbacks["scan-progress"]({
      payload: {
        phase: "checking_missing",
        current_path: "",
        scanned: 10,
        total: 10,
        directory_name: "Fast SSD",
        directory_id: 1,
      },
    });
    expect(activeTask?.label).toBe("Fast SSD: checking missing songs");

    eventCallbacks["scan-progress"]({
      payload: {
        phase: "done",
        current_path: "",
        scanned: 10,
        total: 10,
        directory_name: "Fast SSD",
      },
    });
    expect(collectionStore.isScanning).toBe(false);
    expect(collectionStore.lastScanTime).not.toBeNull();
    expect(activeTask?.status).toBe("done");
    expect(activeTask?.label).toBe("Fast SSD: Library refreshed");
  });

  it("does not create task or toast notifications for silent watcher scans", async () => {
    await (collectionStore as any).init();
    const startSpy = vi.spyOn(tasksStore, "startTask");
    const completeSpy = vi.spyOn(tasksStore, "completeTask");
    toastStore.messages = [];

    eventCallbacks["scan-progress"]({
      payload: {
        phase: "scanning",
        current_path: "/music/song.flac",
        scanned: 1,
        total: 10,
        directory_name: "Music Library",
        silent: true,
      },
    });
    eventCallbacks["scan-progress"]({
      payload: {
        phase: "done",
        current_path: "",
        scanned: 10,
        total: 10,
        directory_name: "Music Library",
        silent: true,
      },
    });

    expect(startSpy).not.toHaveBeenCalled();
    expect(completeSpy).not.toHaveBeenCalled();
    expect(toastStore.messages).toEqual([]);
  });

  it("shows persistent toast when scan completes with external tag changes", async () => {
    await (collectionStore as any).init();
    toastStore.messages = [];

    eventCallbacks["scan-progress"]({
      payload: {
        phase: "done",
        scanned: 10,
        total: 10,
        directory_name: "Music",
        silent: false,
        external_changes: 3,
      },
    });

    await vi.waitFor(() => {
      expect(toastStore.messages.filter((m) => m.type === "library")).toEqual([
        expect.objectContaining({
          text: "Music: 3 songs changed outside Luminous",
          variant: "info",
          type: "library",
          autoDismisses: false,
        }),
      ]);
    });

    // When external_changes is 0, no toast is shown
    toastStore.messages = [];
    eventCallbacks["scan-progress"]({
      payload: {
        phase: "done",
        scanned: 10,
        total: 10,
        directory_name: "Music",
        silent: false,
        external_changes: 0,
      },
    });
    expect(toastStore.messages.filter((m) => m.type === "library")).toEqual([]);

    // When silent is true, no toast is shown
    eventCallbacks["scan-progress"]({
      payload: {
        phase: "done",
        scanned: 10,
        total: 10,
        directory_name: "Music",
        silent: true,
        external_changes: 5,
      },
    });
    expect(toastStore.messages.filter((m) => m.type === "library")).toEqual([]);
  });

  it("adds up watcher batches that finish close together into one Library changes toast", async () => {
    await (collectionStore as any).init();
    vi.useFakeTimers();
    try {
      toastStore.messages = [];
      for (const total_count of [1, 2]) {
        eventCallbacks["batch-processing-started"]({ payload: { total_count } });
        eventCallbacks["batch-processing-completed"]({ payload: { total_count } });
        vi.advanceTimersByTime(1000);
      }
      // The live progress toast gives way as each batch completes, and the tracker keeps the row.
      expect(toastStore.messages).toEqual([]);
      expect(tasksStore.tasks.find((t) => t.id === "watcher-batch")?.status).toBe("done");

      vi.advanceTimersByTime(1000);
      expect(toastStore.messages).toEqual([
        expect.objectContaining({ text: "3 songs updated", type: "library", autoDismisses: true }),
      ]);

      // Closing the progress toast mid-batch still ends in exactly one summary.
      toastStore.messages = [];
      eventCallbacks["batch-processing-started"]({ payload: { total_count: 4 } });
      toastStore.dismissTask("watcher-batch");
      eventCallbacks["batch-processing-completed"]({ payload: { total_count: 4 } });
      vi.advanceTimersByTime(2000);
      expect(toastStore.messages.map((m) => m.text)).toEqual(["4 songs updated"]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("resolves directory display names and scan library names correctly", () => {
    const dirWithNickname = {
      id: 1,
      path: "/media/music/flac",
      is_available: true,
      nickname: "Main Vault",
    };
    expect(getDirectoryDisplayName(dirWithNickname)).toBe("Main Vault");

    const dirWithEmptyNickname = {
      id: 2,
      path: "/media/music/lossy",
      is_available: true,
      nickname: "   ",
    };
    expect(getDirectoryDisplayName(dirWithEmptyNickname)).toBe("lossy");

    const dirWithoutNickname = {
      id: 3,
      path: "D:\\Audio\\Soundtracks",
      is_available: true,
    };
    expect(getDirectoryDisplayName(dirWithoutNickname)).toBe("Soundtracks");

    // resolveScanLibraryName priority
    // 1. directory_name in payload
    expect(
      resolveScanLibraryName(
        {
          phase: "reading_tags",
          scanned: 0,
          total: 0,
          silent: false,
          directory_name: "Explicit Name",
        },
        [dirWithNickname, dirWithoutNickname],
      ),
    ).toBe("Explicit Name");

    // 2. directory_id matching
    expect(
      resolveScanLibraryName(
        { phase: "reading_tags", scanned: 0, total: 0, silent: false, directory_id: 1 },
        [dirWithNickname, dirWithoutNickname],
      ),
    ).toBe("Main Vault");

    // 3. current_path prefix matching
    expect(
      resolveScanLibraryName(
        {
          phase: "reading_tags",
          scanned: 0,
          total: 0,
          silent: false,
          current_path: "/media/music/flac/artist/album/01.flac",
        },
        [dirWithNickname, dirWithoutNickname],
      ),
    ).toBe("Main Vault");

    // 4. Single directory fallback
    expect(
      resolveScanLibraryName({ phase: "reading_tags", scanned: 0, total: 0, silent: false }, [
        dirWithNickname,
      ]),
    ).toBe("Main Vault");
  });

  it("maps scan phases to descriptive localized strings", () => {
    expect(getScanPhaseLabel("discovering")).toBe("discovering files");
    expect(getScanPhaseLabel("reading_tags")).toBe("reading tags");
    expect(getScanPhaseLabel("checking_missing")).toBe("checking missing songs");
    expect(getScanPhaseLabel("resolving_artwork")).toBe("resolving artwork");
    expect(getScanPhaseLabel("updating")).toBe("updating library");
  });

  it("handles pruneMissing songs call with force option", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({
      deleted_songs: 3,
      removed_folders: 2,
      merged_duplicates: 1,
    } as any);
    const result = await collectionStore.pruneMissing();
    expect(invoke).toHaveBeenCalledWith("prune_missing_songs", { force: false });
    expect(result).toEqual({
      deletedSongs: 3,
      removedFolders: 2,
      mergedDuplicates: 1,
      blockedIncident: undefined,
    });

    vi.mocked(invoke).mockResolvedValueOnce({
      deleted_songs: 500,
      removed_folders: 10,
      merged_duplicates: 0,
    } as any);
    const forcedResult = await collectionStore.pruneMissing(true);
    expect(invoke).toHaveBeenCalledWith("prune_missing_songs", { force: true });
    expect(forcedResult).toEqual({
      deletedSongs: 500,
      removedFolders: 10,
      mergedDuplicates: 0,
      blockedIncident: undefined,
    });
  });

  it("handles mass removal safeguard in pruneMissing and activeMassRemovalIncident lifecycle", async () => {
    const mockIncident = {
      id: "inc-1",
      directory_path: "/media/external/music",
      missing_count: 120,
      total_count: 120,
      sample_missing_paths: [],
    };

    // 1. pruneMissing blocked by safeguard
    vi.mocked(invoke).mockResolvedValueOnce({
      deleted_songs: 0,
      removed_folders: 0,
      merged_duplicates: 0,
      blocked_incident: mockIncident,
    } as any);

    const result = await collectionStore.pruneMissing(false);
    expect(result.blockedIncident).toEqual(mockIncident);

    // 2. handleMassRemovalDetected adds to pending and creates a persistent toast with action
    collectionStore.handleMassRemovalDetected(mockIncident);
    expect(collectionStore.pendingMassRemovals).toContainEqual(mockIncident);

    const safeguardToast = toastStore.messages.find((m) => m.variant === "warning" && m.action);
    expect(safeguardToast).toBeDefined();
    expect(safeguardToast?.action?.label).toBeDefined();

    // Click toast action
    safeguardToast?.action?.onClick();
    expect(collectionStore.activeMassRemovalIncident).toEqual(mockIncident);

    // 3. Resolve active incident with "keep"
    vi.mocked(invoke).mockResolvedValueOnce(undefined as any);
    await collectionStore.resolveActiveMassRemoval("keep");
    expect(invoke).toHaveBeenCalledWith("resolve_mass_removal", {
      incidentId: "inc-1",
      action: "keep",
    });
    expect(collectionStore.activeMassRemovalIncident).toBeNull();
    expect(collectionStore.pendingMassRemovals.length).toBe(0);

    // 4. Resolve another incident with "prune"
    collectionStore.activeMassRemovalIncident = mockIncident;
    collectionStore.pendingMassRemovals = [mockIncident];
    vi.mocked(invoke).mockResolvedValueOnce(undefined as any);
    await collectionStore.resolveActiveMassRemoval("prune");
    expect(invoke).toHaveBeenCalledWith("resolve_mass_removal", {
      incidentId: "inc-1",
      action: "prune",
    });
    expect(collectionStore.activeMassRemovalIncident).toBeNull();
    expect(collectionStore.pendingMassRemovals.length).toBe(0);
  });

  describe("relocateDirectoryDialog (#1403)", () => {
    beforeEach(() => {
      i18n.currentLocale = "en-CA";
      for (const m of [...toastStore.messages]) toastStore.dismiss(m.id);
    });

    function failRelocateWith(error: unknown) {
      const base = vi.mocked(invoke).getMockImplementation()!;
      vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
        if (cmd === "relocate_directory") throw error;
        return base(cmd, args);
      });
    }

    it("re-links the folder to the picked location and reports how many songs moved", async () => {
      vi.mocked(open).mockResolvedValue("F:\\Music");
      const base = vi.mocked(invoke).getMockImplementation()!;
      vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) =>
        cmd === "relocate_directory" ? { songs_relocated: 1200 } : base(cmd, args),
      );

      await expect(collectionStore.relocateDirectoryDialog("E:\\Music")).resolves.toBe(true);

      expect(invoke).toHaveBeenCalledWith("relocate_directory", {
        oldPath: "E:\\Music",
        newPath: "F:\\Music",
      });
      expect(invoke).toHaveBeenCalledWith("get_directories");
      expect(invoke).toHaveBeenCalledWith("scan_directories", {
        force: false,
        reason: "folder_relocated",
      });
      expect(toastStore.messages.map((m) => [m.text, m.variant])).toContainEqual([
        "Re-linked 1,200 songs to F:\\Music",
        "success",
      ]);
    });

    it("names a Flatpak folder by its host location, not its portal path (#2972)", async () => {
      vi.mocked(open).mockResolvedValue("/run/user/1000/doc/a1b2/Music");
      const base = vi.mocked(invoke).getMockImplementation()!;
      vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
        if (cmd === "relocate_directory") return { songs_relocated: 2 };
        if (cmd === "resolve_display_path") return "/home/emma/Music";
        return base(cmd, args);
      });

      await collectionStore.relocateDirectoryDialog("/home/emma/Old");

      expect(toastStore.messages.map((m) => m.text)).toContain(
        "Re-linked 2 songs to /home/emma/Music",
      );
    });

    it("does nothing when the folder picker is cancelled", async () => {
      vi.mocked(open).mockResolvedValue(null);

      await expect(collectionStore.relocateDirectoryDialog("E:\\Music")).resolves.toBe(false);

      expect(invoke).not.toHaveBeenCalledWith("relocate_directory", expect.anything());
    });

    it("shows the backend's refusal as an error toast", async () => {
      vi.mocked(open).mockResolvedValue("F:\\Music");
      vi.spyOn(console, "error").mockImplementation(() => {});
      failRelocateWith("E:\\Music is not a watched folder");

      await expect(collectionStore.relocateDirectoryDialog("E:\\Music")).resolves.toBe(false);

      expect(toastStore.messages.map((m) => [m.text, m.variant])).toContainEqual([
        "Couldn't re-link the folder.",
        "error",
      ]);
    });
  });

  it("toggles and persists watchFoldersRealtime and scanOnStartup settings", async () => {
    await collectionStore.setWatchFoldersRealtime(false);
    expect(collectionStore.watchFoldersRealtime).toBe(false);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "watch_folders_realtime",
      value: "false",
    });

    await collectionStore.setScanOnStartup(true);
    expect(collectionStore.scanOnStartup).toBe(true);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "scan_on_startup",
      value: "true",
    });
  });

  it("progressively hydrates remaining songs in chunks when total_songs exceeds initial chunk (#1811)", async () => {
    const chunk1 = [
      { id: 1, title: "Song 1", artist: "Artist", album: "Album", filetype: "MP3" as const },
      { id: 2, title: "Song 2", artist: "Artist", album: "Album", filetype: "MP3" as const },
    ];
    const chunk2 = [
      { id: 3, title: "Song 3", artist: "Artist", album: "Album", filetype: "MP3" as const },
      { id: 4, title: "Song 4", artist: "Artist", album: "Album", filetype: "MP3" as const },
    ];

    vi.mocked(invoke).mockImplementation(async (cmd, args: any) => {
      if (cmd === "get_library_snapshot") {
        return {
          songs: chunk1,
          albums: [{ album: "Album", artist: "Artist", song_count: 4, year: 2020 }],
          artists: [{ name: "Artist", album_count: 1, song_count: 4 }],
          total_songs: 4,
        };
      }
      if (cmd === "get_songs") {
        if (args?.offset === 2) return chunk2;
        return [];
      }
      if (cmd === "get_all_artist_profiles" || cmd === "get_all_album_profiles") return [];
      return null;
    });

    await collectionStore.refreshLibrary();
    expect(collectionStore.songs).toHaveLength(4);
    expect(collectionStore.songs.map((s) => s.id)).toEqual([1, 2, 3, 4]);
  });

  it("handles tag-batch-progress updates without duplicating counter in message text", async () => {
    await (collectionStore as any).init();
    expect(eventCallbacks["tag-batch-progress"]).toBeDefined();

    tasksStore.tasks = [];

    // 1. Pre-started task (e.g. by AlbumTagEditor with album name)
    const taskId = ALBUM_TAG_SAVE_TASK_ID;
    tasksStore.startTask({
      id: taskId,
      label: "Saving tags for Nevermind…",
      total: 13,
      contextName: "Nevermind",
    });

    // In-flight progress update
    eventCallbacks["tag-batch-progress"]({
      payload: {
        current: 10,
        total: 13,
        title: "Come as You Are",
        done: false,
      },
    });

    const activeTask = tasksStore.tasks.find((t) => t.id === taskId);
    expect(activeTask).toBeDefined();
    // Label preserves original descriptive album text, without appending redundant (10/13)
    expect(activeTask?.label).toBe("Saving tags for Nevermind…");
    expect(activeTask?.current).toBe(10);
    expect(activeTask?.total).toBe(13);

    // Completion
    eventCallbacks["tag-batch-progress"]({
      payload: {
        current: 13,
        total: 13,
        title: "Nevermind",
        done: true,
      },
    });
    expect(activeTask?.status).toBe("done");
    expect(activeTask?.label).toBe("Saved tags for Nevermind");

    // 2. Unstarted task (fallback)
    tasksStore.tasks = [];
    eventCallbacks["tag-batch-progress"]({
      payload: {
        current: 3,
        total: 5,
        title: "Song 3",
        done: false,
      },
    });

    const fallbackTask = tasksStore.tasks.find((t) => t.id === taskId);
    expect(fallbackTask).toBeDefined();
    expect(fallbackTask?.label).toBe("Saving tags…");
    expect(fallbackTask?.current).toBe(3);
    expect(fallbackTask?.total).toBe(5);
  });

  it("reloads artistProfiles when library-changed fires (#2100)", async () => {
    let profiles = [
      {
        artist_key: "rock band",
        display_name: "Rock Band",
        bio: "Initial bio",
        tags: ["rock"],
      },
    ];

    const baseImpl = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
      if (cmd === "get_all_artist_profiles") return profiles;
      return baseImpl(cmd, args);
    });

    await (collectionStore as any).init();
    expect(eventCallbacks["library-changed"]).toBeDefined();
    expect(collectionStore.getArtistProfile("Rock Band")?.bio).toBe("Initial bio");
    expect(collectionStore.getArtistProfile("Rock Band")?.tags).toEqual(["rock"]);

    profiles = [
      {
        artist_key: "rock band",
        display_name: "Rock Band",
        bio: "Updated externally",
        tags: ["rock", "prog"],
      },
    ];

    vi.mocked(invoke).mockClear();
    eventCallbacks["library-changed"]();

    await vi.waitFor(() => {
      expect(collectionStore.getArtistProfile("Rock Band")?.bio).toBe("Updated externally");
      expect(collectionStore.getArtistProfile("Rock Band")?.tags).toEqual(["rock", "prog"]);
    });

    const profileCalls = vi
      .mocked(invoke)
      .mock.calls.filter(([cmd]) => cmd === "get_all_artist_profiles");
    expect(profileCalls).toHaveLength(1);
  });

  it("refreshes one artist profile when the backend fills its country (#2095)", async () => {
    const baseImpl = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
      if (cmd === "get_artist_profile") {
        return { artist_key: "Kings of Leon", tags: [], country: "US" };
      }
      return baseImpl(cmd, args);
    });

    await (collectionStore as any).init();
    expect(eventCallbacks["artist-profile-changed"]).toBeDefined();
    expect(collectionStore.getArtistProfile("Kings of Leon")?.country).toBeUndefined();

    eventCallbacks["artist-profile-changed"]({ payload: "Kings of Leon" });

    await vi.waitFor(() => {
      expect(collectionStore.getArtistProfile("Kings of Leon")?.country).toBe("US");
    });
    expect(invoke).toHaveBeenCalledWith("get_artist_profile", { artist: "Kings of Leon" });
  });

  it("finds a path on a disconnected drive whatever its case and separators", () => {
    collectionStore.directories = [{ id: 1, path: "D:\\Music", is_available: false }];

    expect(collectionStore.isPathOnDisconnectedDrive("d:/music/a.flac")).toBe(true);
    expect(collectionStore.isPathOnDisconnectedDrive("D:\\Music2\\a.flac")).toBe(false);
  });
});
