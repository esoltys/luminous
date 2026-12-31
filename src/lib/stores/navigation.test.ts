import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Song, AlbumItem, ArtistItem, Playlist } from "../types";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
  })),
}));

import { collectionStore } from "./collection.svelte";
import { NavigationStore, navigationStore } from "./navigation.svelte";
import { playlistsStore } from "./playlists.svelte";
import { toastStore } from "./toast.svelte";
import { i18n } from "./i18n.svelte";

describe("CollectionStore - artist/album navigation and history", () => {
  beforeEach(() => {
    vi.clearAllMocks();

    vi.mocked(listen).mockImplementation(async () => () => {});

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "geometry_capture_supported":
          return true;
        case "get_all_app_settings":
          return {};
        default:
          return null;
      }
    });
  });

  it("handles navigation helpers viewArtist, viewAlbum, viewPlaylist, and viewAutoPlaylist and clears search terms", () => {
    collectionStore.searchQuery = "some search";
    collectionStore.searchResults = [{ id: 1 } as Song];

    navigationStore.viewArtist("Pink Floyd");
    expect(navigationStore.selectedArtistName).toBe("Pink Floyd");
    expect(navigationStore.activeTab).toBe("collection");
    expect(navigationStore.activeSubTab).toBe("artists");
    expect(collectionStore.searchQuery).toBe("");
    expect(collectionStore.searchResults).toHaveLength(0);

    collectionStore.searchQuery = "another search";
    navigationStore.viewAlbum("Dark Side");
    expect(navigationStore.selectedAlbumName).toBe("Dark Side");
    expect(collectionStore.searchQuery).toBe("");

    collectionStore.searchQuery = "playlist search";
    navigationStore.viewPlaylist(42);
    expect(navigationStore.selectedPlaylistId).toBe(42);
    expect(collectionStore.searchQuery).toBe("");

    collectionStore.searchQuery = "autoplaylist search";
    navigationStore.viewAutoPlaylist({ kind: "favourites" });
    expect(navigationStore.selectedAutoPlaylist).toEqual({ kind: "favourites" });
    expect(collectionStore.searchQuery).toBe("");

    collectionStore.searchQuery = "radio search";
    navigationStore.viewRadioCountry("station-1", "Canada");
    expect(navigationStore.activeTab).toBe("radio");
    expect(collectionStore.searchQuery).toBe("");
  });

  it("viewAlbum sets a one-shot focus-song signal only when given a song id (#1280)", () => {
    navigationStore.viewAlbum("Dark Side", 7);
    expect(navigationStore.pendingFocusSongId).toBe(7);

    navigationStore.viewAlbum("Wish You Were Here");
    expect(navigationStore.pendingFocusSongId).toBeNull();
  });

  it("persists the selected album/artist detail view to localStorage so a relaunch restores it", () => {
    navigationStore.viewAlbum(
      "Dark Side of the Moon",
      undefined,
      "pink floyd\x1fdark side of the moon",
    );
    expect(localStorage.getItem("navigation_selectedAlbumName")).toBe("Dark Side of the Moon");
    expect(localStorage.getItem("navigation_selectedAlbumKey")).toBe(
      "pink floyd\x1fdark side of the moon",
    );
    expect(navigationStore.selectedAlbumKey).toBe("pink floyd\x1fdark side of the moon");
    expect(localStorage.getItem("navigation_selectedArtistName")).toBeNull();

    navigationStore.viewArtist("Pink Floyd");
    expect(localStorage.getItem("navigation_selectedArtistName")).toBe("Pink Floyd");
    expect(localStorage.getItem("navigation_selectedAlbumName")).toBeNull();
    expect(localStorage.getItem("navigation_selectedAlbumKey")).toBeNull();
    expect(navigationStore.selectedAlbumKey).toBeNull();

    navigationStore.selectedArtistName = null;
    expect(localStorage.getItem("navigation_selectedArtistName")).toBeNull();
  });

  it("supports Back/Forward navigation through viewArtist/viewAlbum history", async () => {
    // Flush the microtask-coalesced history record from any earlier test's navigation
    // before establishing our own baseline entry (history is a shared singleton across tests).
    await Promise.resolve();
    navigationStore.selectedArtistName = null;
    navigationStore.selectedAlbumName = null;
    await Promise.resolve();

    navigationStore.viewArtist("History Test Artist");
    await Promise.resolve();

    navigationStore.viewAlbum("History Test Album");
    await Promise.resolve();

    expect(navigationStore.selectedAlbumName).toBe("History Test Album");
    expect(navigationStore.canGoBack).toBe(true);

    navigationStore.goBack();
    expect(navigationStore.selectedArtistName).toBe("History Test Artist");
    expect(navigationStore.selectedAlbumName).toBeNull();
    expect(navigationStore.canGoForward).toBe(true);

    navigationStore.goForward();
    expect(navigationStore.selectedAlbumName).toBe("History Test Album");
    expect(navigationStore.canGoForward).toBe(false);
  });

  it("truncates forward history when navigating anew from a Back'd-into state", async () => {
    await Promise.resolve();

    navigationStore.viewArtist("Artist A");
    await Promise.resolve();
    navigationStore.viewArtist("Artist B");
    await Promise.resolve();

    navigationStore.goBack();
    expect(navigationStore.selectedArtistName).toBe("Artist A");
    expect(navigationStore.canGoForward).toBe(true);

    navigationStore.viewArtist("Artist C");
    await Promise.resolve();

    expect(navigationStore.selectedArtistName).toBe("Artist C");
    expect(navigationStore.canGoForward).toBe(false);

    navigationStore.goBack();
    expect(navigationStore.selectedArtistName).toBe("Artist A");
  });

  it("reconciles and clears stale album, artist, or playlist selections not present in data", () => {
    collectionStore.statsLoaded = true;
    collectionStore.isScanning = false;
    collectionStore.albums = [{ album: "Existing Album" } as AlbumItem];
    collectionStore.artists = [{ name: "Existing Artist" } as ArtistItem];
    playlistsStore.playlists = [{ id: 10, name: "Existing Playlist" } as Playlist];

    // Targets that exist are preserved
    navigationStore.selectedAlbumName = "Existing Album";
    navigationStore.selectedArtistName = "Existing Artist";
    navigationStore.selectedPlaylistId = 10;
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("Existing Album");
    expect(navigationStore.selectedArtistName).toBe("Existing Artist");
    expect(navigationStore.selectedPlaylistId).toBe(10);

    // Stale targets that do not exist are cleared (self-healed)
    navigationStore.selectedAlbumName = "Nonexistent Album";
    navigationStore.selectedArtistName = "Nonexistent Artist";
    navigationStore.selectedPlaylistId = 999;
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBeNull();
    expect(navigationStore.selectedArtistName).toBeNull();
    expect(navigationStore.selectedPlaylistId).toBeNull();
  });

  it("opens an album named with a track's differently-cased spelling under the grid's spelling (#1752)", () => {
    collectionStore.statsLoaded = true;
    collectionStore.isScanning = false;
    collectionStore.albums = [{ album: "Songs of the Sea" } as AlbumItem];

    navigationStore.viewAlbum("Songs Of The Sea ");
    expect(navigationStore.selectedAlbumName).toBe("Songs of the Sea");

    // A restored selection in another spelling is the same album, not stale.
    navigationStore.selectedAlbumName = "SONGS OF THE SEA";
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("SONGS OF THE SEA");
  });

  it("synchronizes playlistsStore when viewPlaylist is called or selectedPlaylistId is set", async () => {
    playlistsStore.playlists = [
      { id: 1, name: "Queue", is_queue: true } as Playlist,
      { id: 42, name: "Custom Playlist", is_queue: false } as Playlist,
    ];
    playlistsStore.activePlaylistId = 1;

    navigationStore.viewPlaylist(42);
    expect(navigationStore.selectedPlaylistId).toBe(42);
    expect(playlistsStore.activePlaylistId).toBe(42);

    playlistsStore.activePlaylistId = 1;
    navigationStore.selectedPlaylistId = 42;
    expect(playlistsStore.activePlaylistId).toBe(42);
  });
});

describe("navigationStore - settings sub-tab restore", () => {
  beforeEach(() => {
    navigationStore.settingsSubTab = "general";
  });

  it("restores a saved tab", () => {
    navigationStore.restoreSettingsSubTab("equalizer");
    expect(navigationStore.settingsSubTab).toBe("equalizer");
  });

  it("keeps an explicit General request after a restore", () => {
    navigationStore.restoreSettingsSubTab("equalizer");
    navigationStore.openSettings("general");
    expect(navigationStore.settingsSubTab).toBe("general");
    expect(navigationStore.activeTab).toBe("settings");
  });

  it("maps the legacy folders tab to sources", () => {
    navigationStore.restoreSettingsSubTab("folders");
    expect(navigationStore.settingsSubTab).toBe("sources");
  });

  it("ignores missing and unknown values", () => {
    navigationStore.restoreSettingsSubTab("themes");
    navigationStore.restoreSettingsSubTab(undefined);
    navigationStore.restoreSettingsSubTab("bogus");
    expect(navigationStore.settingsSubTab).toBe("themes");
  });

  it("resets an invalid current settings sub-tab to about when backend value is missing or unknown", () => {
    (navigationStore as unknown as { settingsSubTab: string }).settingsSubTab = "removed_tab";
    navigationStore.restoreSettingsSubTab(undefined);
    expect(navigationStore.settingsSubTab).toBe("about");

    (navigationStore as unknown as { settingsSubTab: string }).settingsSubTab = "removed_tab";
    navigationStore.restoreSettingsSubTab("also_removed");
    expect(navigationStore.settingsSubTab).toBe("about");
  });
});

describe("NavigationStore - persisted tab validation and migration", () => {
  afterEach(() => {
    localStorage.clear();
  });

  it("falls back to safe defaults and rewrites localStorage for removed or renamed tabs", () => {
    localStorage.setItem("navigation_activeTab", "removed_view");
    localStorage.setItem("navigation_activeSubTab", "removed_sub");
    localStorage.setItem("navigation_playlistsSubTab", "removed_playlists_sub");
    localStorage.setItem("navigation_settingsSubTab", "removed_settings_tab");

    const store = new NavigationStore();

    expect(store.activeTab).toBe("home");
    expect(store.activeSubTab).toBe("songs");
    expect(store.playlistsSubTab).toBe("custom");
    expect(store.settingsSubTab).toBe("about");
    expect(localStorage.getItem("navigation_activeTab")).toBe("home");
    expect(localStorage.getItem("navigation_activeSubTab")).toBe("songs");
    expect(localStorage.getItem("navigation_playlistsSubTab")).toBe("custom");
    expect(localStorage.getItem("navigation_settingsSubTab")).toBe("about");
  });

  it("migrates legacy folders settings tab in localStorage", () => {
    localStorage.setItem("navigation_settingsSubTab", "folders");
    const store = new NavigationStore();

    expect(store.settingsSubTab).toBe("sources");
    expect(localStorage.getItem("navigation_settingsSubTab")).toBe("sources");
  });

  it("falls back to home and songs and preserves a valid settings tab when backend settings contain removed tabs", () => {
    const store = new NavigationStore();
    store.activeTab = "stats";
    store.activeSubTab = "albums";
    store.settingsSubTab = "general";

    const { migratedSettingsTab } = store.restoreFromSettings({
      active_tab: "removed_page",
      active_sub_tab: "removed_sub",
      active_settings_tab: "removed_settings",
    });

    expect(store.activeTab).toBe("home");
    expect(store.activeSubTab).toBe("songs");
    expect(store.settingsSubTab).toBe("general");
    expect(migratedSettingsTab).toBeNull();
  });

  it("migrates legacy equalizer active_tab and folders active_settings_tab from backend settings", () => {
    const store = new NavigationStore();

    expect(
      store.restoreFromSettings({
        active_tab: "equalizer",
        active_settings_tab: "general",
      }),
    ).toEqual({ migratedSettingsTab: "equalizer" });
    expect(store.activeTab).toBe("settings");
    expect(store.settingsSubTab).toBe("equalizer");

    expect(
      store.restoreFromSettings({
        active_tab: "settings",
        active_settings_tab: "folders",
      }),
    ).toEqual({ migratedSettingsTab: "sources" });
    expect(store.activeTab).toBe("settings");
    expect(store.settingsSubTab).toBe("sources");

    expect(
      store.restoreFromSettings({
        active_tab: "settings",
        active_settings_tab: "constructor",
      }),
    ).toEqual({ migratedSettingsTab: null });
    expect(store.settingsSubTab).toBe("sources");
  });
});

describe("navigationStore - Files location", () => {
  const music = { kind: "folder", id: 1 } as const;

  beforeEach(() => {
    navigationStore.activeTab = "collection";
    navigationStore.filesLocation = null;
  });

  it("opens the overview, or a folder of a source, and saves where it is", () => {
    navigationStore.viewFiles();
    expect(navigationStore.activeTab).toBe("files");
    expect(navigationStore.filesLocation).toBeNull();
    expect(localStorage.getItem("navigation_filesLocation")).toBeNull();

    navigationStore.viewFiles(music, ["Rock", "Live"]);
    expect(navigationStore.filesLocation).toEqual({ source: music, path: ["Rock", "Live"] });
    expect(JSON.parse(localStorage.getItem("navigation_filesLocation")!)).toEqual({
      source: music,
      path: ["Rock", "Live"],
    });
  });

  it("goes back to the previous folder", async () => {
    navigationStore.viewFiles(music, ["Rock"]);
    await Promise.resolve();
    navigationStore.viewFiles(music, ["Rock", "Live"]);
    await Promise.resolve();

    navigationStore.goBack();
    expect(navigationStore.activeTab).toBe("files");
    expect(navigationStore.filesLocation).toEqual({ source: music, path: ["Rock"] });
  });

  describe("openInFiles", () => {
    beforeEach(() => {
      navigationStore.pendingFilesArrival = null;
      toastStore.messages = [];
    });

    it("opens the target's folder with its file selected and marked as arrived at", () => {
      navigationStore.openInFiles({
        source: music,
        path: ["Katatonia", "2006"],
        selectedName: "11 The Itch.flac",
        exact: true,
      });

      expect(navigationStore.activeTab).toBe("files");
      expect(navigationStore.filesLocation).toEqual({
        source: music,
        path: ["Katatonia", "2006"],
        selectedName: "11 The Itch.flac",
      });
      expect(navigationStore.pendingFilesArrival).toBe("11 The Itch.flac");
      expect(toastStore.messages).toHaveLength(0);
    });

    it("opens an album's folder with nothing selected", () => {
      navigationStore.openInFiles({
        source: music,
        path: ["Katatonia", "2006"],
        selectedName: null,
        exact: true,
      });

      expect(navigationStore.filesLocation).toEqual({ source: music, path: ["Katatonia", "2006"] });
      expect(navigationStore.pendingFilesArrival).toBeNull();
    });

    it("says so when the target moved and this is the nearest folder still there", () => {
      navigationStore.openInFiles({
        source: music,
        path: ["Katatonia"],
        selectedName: null,
        exact: false,
      });

      expect(navigationStore.filesLocation).toEqual({ source: music, path: ["Katatonia"] });
      expect(toastStore.messages.map((m) => m.text)).toEqual([i18n.t("files.movedShowingNearest")]);
    });

    it("goes back in one step, and forward re-selects the file without marking it again", async () => {
      navigationStore.viewAlbum("The Great Cold Distance");
      await Promise.resolve();
      navigationStore.openInFiles({
        source: music,
        path: ["Katatonia", "2006"],
        selectedName: "11 The Itch.flac",
        exact: true,
      });
      await Promise.resolve();
      navigationStore.pendingFilesArrival = null; // consumed by the browser

      navigationStore.goBack();
      expect(navigationStore.activeTab).toBe("collection");
      expect(navigationStore.selectedAlbumName).toBe("The Great Cold Distance");

      navigationStore.goForward();
      expect(navigationStore.filesLocation?.selectedName).toBe("11 The Itch.flac");
      expect(navigationStore.pendingFilesArrival).toBeNull();
    });
  });
});

describe("navigationStore - tab availability (#2279)", () => {
  const queue = { id: 1, name: "Queue", is_queue: true, dynamic_enabled: false } as Playlist;
  const stationList = {
    id: 4,
    name: "soma_fm",
    is_queue: false,
    dynamic_enabled: false,
    kind: "station_list",
  } as Playlist;
  const custom = {
    id: 5,
    name: "Road Trip",
    is_queue: false,
    dynamic_enabled: false,
    kind: "custom",
  } as Playlist;
  let savedPlaylists: Playlist[];

  beforeEach(() => {
    savedPlaylists = playlistsStore.playlists;
    collectionStore.statsLoaded = true;
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 0 };
  });

  afterEach(() => {
    playlistsStore.playlists = savedPlaylists;
  });

  it("keeps library tabs available while stats load, and hides them on an empty library", () => {
    collectionStore.statsLoaded = false;
    expect(navigationStore.libraryTabsAvailable).toBe(true);
    collectionStore.statsLoaded = true;
    expect(navigationStore.libraryTabsAvailable).toBe(false);
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 1 };
    expect(navigationStore.libraryTabsAvailable).toBe(true);
  });

  it("makes Playlists available on an empty library once the user has a playlist", () => {
    playlistsStore.playlists = [queue, stationList];
    expect(navigationStore.playlistsTabAvailable).toBe(false);
    playlistsStore.playlists = [queue, stationList, custom];
    expect(navigationStore.playlistsTabAvailable).toBe(true);
  });

  it("never strands a station list opened from My Radio on an empty library (#2479)", () => {
    playlistsStore.playlists = [queue, stationList];
    navigationStore.activeTab = "playlists";
    navigationStore.selectedPlaylistId = stationList.id;
    expect(navigationStore.activeTabStranded).toBe(false);
    navigationStore.selectedPlaylistId = null;
    expect(navigationStore.activeTabStranded).toBe(true);
    navigationStore.activeTab = "home";
  });

  it("counts Playlists as available until playlists have loaded, so a restored tab isn't bounced", () => {
    playlistsStore.playlists = [];
    expect(navigationStore.playlistsTabAvailable).toBe(true);
  });
});

describe("leaving a detail page for search results (#3196)", () => {
  it.each([
    ["searchLibrary", "songs"],
    ["viewArtistsMatching", "artists"],
  ] as const)("%s closes the open album or artist", (method, subTab) => {
    navigationStore.selectedAlbumName = "Abbey Road";
    navigationStore.selectedArtistName = "The Beatles";

    navigationStore[method]("beatles");

    expect(navigationStore.selectedAlbumName).toBeNull();
    expect(navigationStore.selectedArtistName).toBeNull();
    expect(navigationStore.activeSubTab).toBe(subTab);
    expect(collectionStore.searchQuery).toBe("beatles");
  });
});

describe("history onto a detail page (#3196)", () => {
  it("drops a query typed after leaving it", async () => {
    await collectionStore.search("");
    navigationStore.activeTab = "collection";
    navigationStore.activeSubTab = "albums";
    navigationStore.selectedAlbumName = "Abbey Road";
    await Promise.resolve();
    navigationStore.searchLibrary("beatles");
    await Promise.resolve();

    navigationStore.goBack();

    expect(navigationStore.selectedAlbumName).toBe("Abbey Road");
    expect(collectionStore.searchQuery).toBe("");
  });
});

describe("Back and Forward keep each view's search and filter (#3384)", () => {
  const settle = () => Promise.resolve();

  it("returns to the filtered album grid, and Forward to the unfiltered album", async () => {
    navigationStore.activeTab = "collection";
    navigationStore.activeSubTab = "albums";
    navigationStore.selectedArtistName = null;
    navigationStore.selectedAlbumName = null;
    await settle();
    await collectionStore.search("Stellaris");

    navigationStore.viewAlbum("Stellaris Suite");
    await settle();
    expect(collectionStore.searchQuery).toBe("");

    navigationStore.goBack();
    expect(navigationStore.selectedAlbumName).toBeNull();
    expect(collectionStore.searchQuery).toBe("Stellaris");

    navigationStore.goForward();
    expect(navigationStore.selectedAlbumName).toBe("Stellaris Suite");
    expect(collectionStore.searchQuery).toBe("");
  });

  it("adds no history entry for typing", async () => {
    navigationStore.viewArtist("Before Typing");
    await settle();
    navigationStore.viewArtist("Typing Here");
    await settle();
    await collectionStore.search("abc");

    navigationStore.goBack();

    expect(navigationStore.selectedArtistName).toBe("Before Typing");
  });

  it("restores the folder filter after opening a subfolder", async () => {
    const source = { kind: "folder", id: 1 } as const;
    navigationStore.viewFiles(source, ["Games"]);
    await settle();
    navigationStore.filesFilter = "stell";

    navigationStore.viewFiles(source, ["Games", "Stellaris"]);
    await settle();
    expect(navigationStore.filesFilter).toBe("");

    navigationStore.goBack();
    expect(navigationStore.filesFilter).toBe("stell");
    navigationStore.goForward();
    expect(navigationStore.filesFilter).toBe("");
  });
});

describe("navigationStore.reconcile - retargeting renamed albums (#3455)", () => {
  const settle = () => Promise.resolve();

  beforeEach(() => {
    collectionStore.statsLoaded = true;
    collectionStore.isScanning = false;
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 2 };
  });

  it("retargets selectedAlbumKey and selectedAlbumName when album title, artist, or compilation flag changes", async () => {
    collectionStore.albums = [
      { album: "Old Title", album_key: "old artist\x1fold title" } as AlbumItem,
    ];
    collectionStore.songs = [
      {
        id: 1,
        album: "Old Title",
        artist: "Old Artist",
        album_artist: "Old Artist",
        compilation: false,
      } as Song,
      {
        id: 2,
        album: "Old Title",
        artist: "Old Artist",
        album_artist: "Old Artist",
        compilation: false,
      } as Song,
    ];

    navigationStore.viewAlbum("Old Title", undefined, "old artist\x1fold title");
    navigationStore.setSelectedAlbumSongIds([1, 2]);
    await settle();

    // 1. Title changed
    collectionStore.albums = [
      { album: "New Title", album_key: "old artist\x1fnew title" } as AlbumItem,
    ];
    collectionStore.songs = collectionStore.songs.map((s) => ({ ...s, album: "New Title" }));
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("New Title");
    expect(navigationStore.selectedAlbumKey).toBe("old artist\x1fnew title");

    // 2. album_artist changed
    collectionStore.albums = [
      { album: "New Title", album_key: "new artist\x1fnew title" } as AlbumItem,
    ];
    collectionStore.songs = collectionStore.songs.map((s) => ({
      ...s,
      album_artist: "New Artist",
    }));
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("New Title");
    expect(navigationStore.selectedAlbumKey).toBe("new artist\x1fnew title");

    // 3. Compilation flag flipped
    collectionStore.albums = [{ album: "New Title", album_key: "[va]\x1fnew title" } as AlbumItem];
    collectionStore.songs = collectionStore.songs.map((s) => ({ ...s, compilation: true }));
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("New Title");
    expect(navigationStore.selectedAlbumKey).toBe("[va]\x1fnew title");
  });

  it("retargets to the strict majority album and clears when tracks split without a majority", () => {
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 3 };
    collectionStore.albums = [
      { album: "Majority Album", album_key: "artist\x1fmajority album" } as AlbumItem,
      { album: "Other Album", album_key: "artist\x1fother album" } as AlbumItem,
    ];
    collectionStore.songs = [
      { id: 1, album: "Majority Album", artist: "Artist", compilation: false } as Song,
      { id: 2, album: "Majority Album", artist: "Artist", compilation: false } as Song,
      { id: 3, album: "Other Album", artist: "Artist", compilation: false } as Song,
    ];

    navigationStore.viewAlbum("Original", undefined, "artist\x1foriginal");
    navigationStore.setSelectedAlbumSongIds([1, 2, 3]);
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("Majority Album");
    expect(navigationStore.selectedAlbumKey).toBe("artist\x1fmajority album");

    // Tie split (1 vs 1) clears selection cleanly
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 2 };
    collectionStore.songs = [
      { id: 1, album: "Majority Album", artist: "Artist", compilation: false } as Song,
      { id: 2, album: "Other Album", artist: "Artist", compilation: false } as Song,
    ];
    navigationStore.viewAlbum("Original", undefined, "artist\x1foriginal");
    navigationStore.setSelectedAlbumSongIds([1, 2]);
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBeNull();
    expect(navigationStore.selectedAlbumKey).toBeNull();
  });

  it("clears selection when tracked songs are actually removed from the library", () => {
    collectionStore.albums = [];
    collectionStore.songs = [];
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 0 };

    navigationStore.viewAlbum("Deleted Album", undefined, "artist\x1fdeleted album");
    navigationStore.setSelectedAlbumSongIds([10, 11]);
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBeNull();
    expect(navigationStore.selectedAlbumKey).toBeNull();
  });

  it("defers clearing while chunked library hydration has not loaded the tracked songs yet", () => {
    collectionStore.albums = [{ album: "New Name", album_key: "artist\x1fnew name" } as AlbumItem];
    // Simulate first hydration chunk where total_songs > loaded songs.
    collectionStore.songs = [
      { id: 999, album: "Unrelated", artist: "Someone", compilation: false } as Song,
    ];
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 5000 };

    navigationStore.viewAlbum("Old Name", undefined, "artist\x1fold name");
    navigationStore.setSelectedAlbumSongIds([3001, 3002]);
    navigationStore.reconcile();

    expect(navigationStore.selectedAlbumName).toBe("Old Name");
    expect(navigationStore.selectedAlbumKey).toBe("artist\x1fold name");

    // Once the chunk carrying those songs arrives, reconcile retargets.
    collectionStore.songs = [
      ...collectionStore.songs,
      { id: 3001, album: "New Name", artist: "Artist", compilation: false } as Song,
      { id: 3002, album: "New Name", artist: "Artist", compilation: false } as Song,
    ];
    navigationStore.reconcile();
    expect(navigationStore.selectedAlbumName).toBe("New Name");
    expect(navigationStore.selectedAlbumKey).toBe("artist\x1fnew name");
  });

  it("replaces the current history entry in place on retarget so Back does not return to the dead key", async () => {
    navigationStore.viewArtist("Artist");
    await settle();

    collectionStore.albums = [
      { album: "Old Album", album_key: "artist\x1fold album" } as AlbumItem,
    ];
    collectionStore.songs = [
      { id: 1, album: "Old Album", artist: "Artist", compilation: false } as Song,
    ];
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 1 };
    navigationStore.viewAlbum("Old Album", undefined, "artist\x1fold album");
    navigationStore.setSelectedAlbumSongIds([1]);
    await settle();

    // Rename happens
    collectionStore.albums = [
      { album: "New Album", album_key: "artist\x1fnew album" } as AlbumItem,
    ];
    collectionStore.songs = [
      { id: 1, album: "New Album", artist: "Artist", compilation: false } as Song,
    ];
    navigationStore.reconcile();
    await settle();

    expect(navigationStore.selectedAlbumName).toBe("New Album");
    navigationStore.goBack();
    expect(navigationStore.selectedArtistName).toBe("Artist");
    expect(navigationStore.selectedAlbumName).toBeNull();

    navigationStore.goForward();
    expect(navigationStore.selectedAlbumName).toBe("New Album");
    expect(navigationStore.selectedAlbumKey).toBe("artist\x1fnew album");
  });
});
