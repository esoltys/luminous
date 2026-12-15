import { describe, it, expect, vi } from "vitest";
import {
  autoContinueRunStarts,
  autoPlaylistRefFromPlaylist,
  extractDecadeNumber,
  hasBackingRow,
  hasFillMode,
  getDaypartMixLabel,
  getDaypartMixSourceLabel,
  getDecadeDisplayLabel,
  getPlaylistKindAndSubtitle,
  getPlaylistCapabilities,
  getPlaylistDisplayName,
  getPopulationModeSuffix,
  isAutoContinueItem,
  isSmartPlaylist,
  isStationList,
  isSystemAutoPlaylist,
  playInQueue,
  playlistArtistNames,
} from "./playlist";
import type { Playlist, PlaylistItem, PlaylistKind, Song } from "../types";
import { i18n } from "../stores/i18n.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { playerStore } from "../stores/player.svelte";
import { playlistsStore } from "../stores/playlists.svelte";

describe("playlist utils", () => {
  it("returns base name for non-dynamic playlists", () => {
    const playlist: Playlist = {
      id: 1,
      name: "My Favorites",
      created: 100,
      updated: 100,
      track_count: 5,
      dynamic_enabled: false,
      is_queue: false,
      kind: "custom",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("My Favorites");
  });

  it("returns base name for a curated genre auto-playlist (tag:) in 'all' mode", () => {
    const playlist: Playlist = {
      id: 2,
      name: "Rock",
      dynamic_spec: "tag:Rock",
      population_mode: "all",
      created: 100,
      updated: 100,
      track_count: 25,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Rock");
  });

  it("appends mode suffix for dynamic auto-playlist when mode is set", () => {
    const playlistDeepCuts: Playlist = {
      id: 3,
      name: "1980s",
      dynamic_spec: "decade:1980s",
      population_mode: "deep_cuts",
      created: 100,
      updated: 100,
      track_count: 10,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlistDeepCuts)).toBe("80s Deep Cuts");

    const playlistFavourites: Playlist = {
      id: 4,
      name: "Jazz",
      dynamic_spec: "tag:Jazz",
      population_mode: "favourites",
      created: 100,
      updated: 100,
      track_count: 15,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlistFavourites)).toBe("Jazz Favourites");
  });

  it("returns mode suffix strings correctly", () => {
    expect(getPopulationModeSuffix("deep_cuts")).toBe("Deep Cuts");
    expect(getPopulationModeSuffix("favourites")).toBe("Favourites");
    expect(getPopulationModeSuffix("familiar")).toBe("Essentials");
    expect(getPopulationModeSuffix("discover")).toBe("Discover");
    expect(getPopulationModeSuffix("all")).toBe("");
  });

  // #548: genre auto-playlists are now keyed one row per curated tag —
  // `name` is already the plain curated tag name (a sub-genre chip like
  // "Death Metal" has its own row, entirely separate from its parent
  // card's "Metal" row), so there's no combined "Metal; Death Metal" value
  // left to strip a segment out of the way the old bare-genre convention
  // required.
  it("shows a curated sub-genre chip's own plain name unaffected", () => {
    const subgenrePlaylist: Playlist = {
      id: 5,
      name: "Death Metal",
      dynamic_spec: "tag:Death Metal",
      population_mode: "all",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(subgenrePlaylist)).toBe("Death Metal");

    const otherSubgenrePlaylist: Playlist = {
      id: 6,
      name: "Indie Pop",
      dynamic_spec: "tag:Indie Pop",
      population_mode: "all",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(otherSubgenrePlaylist)).toBe("Indie Pop");
  });

  it("appends the mode suffix to a curated sub-genre chip's name", () => {
    const playlist: Playlist = {
      id: 7,
      name: "Death Metal",
      dynamic_spec: "tag:Death Metal",
      population_mode: "favourites",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Death Metal Favourites");
  });

  it("leaves single-value genre auto-playlist names unaffected", () => {
    const playlist: Playlist = {
      id: 8,
      name: "Jazz",
      dynamic_spec: "tag:Jazz",
      population_mode: "all",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Jazz");
  });

  it("leaves a non-dynamic playlist name containing ';' unaffected", () => {
    const playlist: Playlist = {
      id: 9,
      name: "Rock; Indie Faves",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: false,
      is_queue: false,
      kind: "custom",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Rock; Indie Faves");
  });

  it("leaves a Smart Playlist name containing ';' unaffected", () => {
    const playlist: Playlist = {
      id: 10,
      name: "Metal; Death Metal Favourites (Smart)",
      dynamic_spec: "genre:metal rating:>=4",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: true,
      is_queue: false,
      kind: "smart",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Metal; Death Metal Favourites (Smart)");
  });

  it("appends the population-mode suffix to a Smart Playlist like an auto category", () => {
    const playlist: Playlist = {
      id: 11,
      name: "Canadian",
      dynamic_spec: "genre:canadian",
      population_mode: "deep_cuts",
      created: 100,
      updated: 100,
      track_count: 8,
      dynamic_enabled: true,
      is_queue: false,
      kind: "smart",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Canadian Deep Cuts");
    expect(getPlaylistDisplayName({ ...playlist, population_mode: "all" })).toBe("Canadian");
  });

  it("never appends a population-mode suffix to the Missing Metadata auto-playlist (#367)", () => {
    const playlist: Playlist = {
      id: 11,
      name: "Missing metadata",
      dynamic_spec: "missingmeta",
      population_mode: "favourites",
      created: 100,
      updated: 100,
      track_count: 3,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Missing metadata");
  });

  it("resolves language code to localized display name", () => {
    const playlist: Playlist = {
      id: 12,
      name: "jpn",
      dynamic_spec: "language:jpn",
      population_mode: "all",
      created: 100,
      updated: 100,
      track_count: 10,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Japanese");
  });

  it("resolves a country code to its localized name", () => {
    const playlist: Playlist = {
      id: 13,
      name: "CA",
      dynamic_spec: "artistcountry:CA",
      population_mode: "all",
      created: 100,
      updated: 100,
      track_count: 30,
      dynamic_enabled: true,
      is_queue: false,
      kind: "system_auto",
    };
    expect(getPlaylistDisplayName(playlist)).toBe("Canada");
  });
});

describe("Auto Continue rows (#1235)", () => {
  const item = (uuid: string, metadata?: string): PlaylistItem => ({
    id: 0,
    playlist_id: 1,
    position: 0,
    item_type: "song",
    uuid,
    additional_metadata: metadata,
  });
  const AUTO = '{"autoContinue":true}';

  it("recognises only rows tagged autoContinue", () => {
    expect(isAutoContinueItem(item("a", AUTO))).toBe(true);
    expect(isAutoContinueItem(item("b"))).toBe(false);
    expect(isAutoContinueItem(item("c", '{"autoContinue":false}'))).toBe(false);
    expect(isAutoContinueItem(item("d", "not json"))).toBe(false);
  });

  it("marks the first row of each run of Auto Continue songs", () => {
    const rows = [item("u1"), item("a1", AUTO), item("a2", AUTO), item("u2"), item("a3", AUTO)];
    expect([...autoContinueRunStarts(rows)]).toEqual(["a1", "a3"]);
  });
});

describe("Moment Mix label", () => {
  it("localizes the bucket name from dynamic_spec, not the stored English name", async () => {
    await i18n.setLocale("it");
    try {
      expect(getDaypartMixLabel("daypart:afternoon:2026-10-05:Deep Cuts", "Afternoon mix")).toBe(
        "Mix del pomeriggio",
      );
      expect(getDaypartMixLabel("daypart:latenight:2026-10-05:", "Late night mix")).toBe(
        "Mix della notte",
      );
    } finally {
      i18n.currentLocale = "en-CA";
    }
  });

  it("falls back to the stored name for an unknown bucket or a non-daypart spec", () => {
    expect(getDaypartMixLabel("daypart:brunch:2026-10-05:", "Brunch Mix")).toBe("Brunch Mix");
    expect(getDaypartMixLabel("tag:Jazz", "Jazz")).toBe("Jazz");
    expect(getDaypartMixLabel(null, "X")).toBe("X");
  });
});

describe("getDaypartMixSourceLabel", () => {
  it("returns the picked genre grouping, keeping a colon in its name", () => {
    expect(getDaypartMixSourceLabel("daypart:latenight:2026-10-12:Folk Metal")).toBe("Folk Metal");
    expect(getDaypartMixSourceLabel("daypart:morning:2026-10-12:Pop: Indie")).toBe("Pop: Indie");
  });

  it("shows Explore Your Library for the random-fill marker", () => {
    expect(getDaypartMixSourceLabel("daypart:latenight:2026-10-12:")).toBe(
      i18n.t("home.exploreLibrary"),
    );
  });

  it("returns null for a non-daypart or missing spec", () => {
    expect(getDaypartMixSourceLabel("tag:Jazz")).toBeNull();
    expect(getDaypartMixSourceLabel(null)).toBeNull();
  });
});

describe("getPlaylistDisplayName for the built-in Queue", () => {
  it("localizes the Queue and leaves user playlists as named", async () => {
    await i18n.setLocale("ru");
    expect(getPlaylistDisplayName({ name: "Queue", is_queue: true })).toBe("Очередь");
    expect(getPlaylistDisplayName({ name: "Queue", is_queue: false })).toBe("Queue");
    i18n.currentLocale = "en-CA";
  });
});

describe("autoPlaylistRefFromPlaylist & getPlaylistKindAndSubtitle", () => {
  const makePlaylist = (
    name: string,
    dynamic_spec?: string,
    dynamic_enabled = true,
    kind: PlaylistKind = "system_auto",
  ): Playlist => ({
    id: 42,
    name,
    created: 100,
    updated: 200,
    track_count: 10,
    dynamic_enabled,
    dynamic_spec,
    is_queue: kind === "queue",
    kind,
  });

  it("maps bpmrange: specs to bpm ref and formatted BPM subtitle", () => {
    const pl = makePlaylist("Uptempo BPM", "bpmrange:115-130");
    expect(autoPlaylistRefFromPlaylist(pl)).toEqual({
      kind: "bpm",
      selector: "115-130",
      playlistId: 42,
      updated: 200,
    });
    expect(getPlaylistKindAndSubtitle(pl)).toEqual({
      kind: "bpm",
      subtitle: "115–130 BPM",
    });
  });

  it("maps all other system auto-playlist specs to their matching kind", () => {
    expect(autoPlaylistRefFromPlaylist(makePlaylist("1980s", "decade:1980s"))).toMatchObject({
      kind: "decade",
      selector: "1980s",
    });
    expect(autoPlaylistRefFromPlaylist(makePlaylist("Rock", "tag:Rock"))).toMatchObject({
      kind: "genre",
      selector: "Rock",
    });
    expect(
      autoPlaylistRefFromPlaylist(makePlaylist("Canadian", "artisttag:Canadian")),
    ).toMatchObject({
      kind: "artist_tag",
      selector: "Canadian",
    });
    expect(autoPlaylistRefFromPlaylist(makePlaylist("Japanese", "language:jpn"))).toMatchObject({
      kind: "language",
      selector: "jpn",
    });
    expect(autoPlaylistRefFromPlaylist(makePlaylist("CA", "artistcountry:CA"))).toMatchObject({
      kind: "country",
      selector: "CA",
    });
    expect(
      autoPlaylistRefFromPlaylist(makePlaylist("Mine", "country:ca", true, "smart")),
    ).toBeNull();
    expect(
      autoPlaylistRefFromPlaylist(makePlaylist("Missing metadata", "missingmeta")),
    ).toMatchObject({
      kind: "missing_metadata",
    });
    expect(autoPlaylistRefFromPlaylist(makePlaylist("Missing MBID", "missingmbid"))).toMatchObject({
      kind: "missing_musicbrainz",
    });
    expect(
      autoPlaylistRefFromPlaylist(
        makePlaylist("Afternoon mix", "daypart:afternoon:2026-11-15:Rock"),
      ),
    ).toMatchObject({
      kind: "daypart",
    });
  });

  it("returns null ref for plain custom playlists and smart playlists, while keeping their card metadata", () => {
    const custom = makePlaylist("Road Trip", undefined, false, "custom");
    expect(autoPlaylistRefFromPlaylist(custom)).toBeNull();
    expect(getPlaylistKindAndSubtitle(custom).kind).toBe("manual");

    const smart = makePlaylist("High Rated Rock", "genre:rock rating:>=4", true, "smart");
    expect(autoPlaylistRefFromPlaylist(smart)).toBeNull();
    expect(getPlaylistKindAndSubtitle(smart)).toEqual({
      kind: "smart",
      subtitle: i18n.t("playlists.smartPlaylistLabel"),
    });
  });

  it("treats user smart playlists with kind: 'smart' as smart even when spec starts with language:/decade:/tag:", () => {
    for (const spec of ["language:ja", "decade:1980s", "tag:canadian", "tag:Rock; rating:>=4"]) {
      const smart: Playlist = makePlaylist("User Smart", spec, true, "smart");
      expect(autoPlaylistRefFromPlaylist(smart), spec).toBeNull();
      expect(getPlaylistKindAndSubtitle(smart), spec).toEqual({
        kind: "smart",
        subtitle: i18n.t("playlists.smartPlaylistLabel"),
      });
    }
  });

  it("gives every playlist a kind and subtitle, with user-made lists as manual Custom Playlists", () => {
    const smart = { kind: "smart", subtitle: i18n.t("playlists.smartPlaylistLabel") };
    const manual = { kind: "manual", subtitle: i18n.t("playlists.customPlaylistLabel") };
    expect(getPlaylistKindAndSubtitle(makePlaylist("Queue", undefined, false, "queue"))).toEqual({
      kind: "queue",
      subtitle: null,
    });
    expect(getPlaylistKindAndSubtitle(makePlaylist("1980s", "decade:1980s")).kind).toBe("decade");
    expect(getPlaylistKindAndSubtitle(makePlaylist("Mine", "genre:rock", true, "smart"))).toEqual(
      smart,
    );
    expect(
      getPlaylistKindAndSubtitle(makePlaylist("Soma", "tag:ambient", true, "station_list")),
    ).toEqual(smart);
    expect(
      getPlaylistKindAndSubtitle(makePlaylist("Road Trip", undefined, false, "custom")),
    ).toEqual(manual);
    expect(
      getPlaylistKindAndSubtitle(makePlaylist("Kootenay Radio", undefined, false, "station_list")),
    ).toEqual(manual);
  });
});

describe("playlist kind predicates and capabilities", () => {
  it("classifies playlists by backend kind", () => {
    expect(isSmartPlaylist({ kind: "smart" })).toBe(true);
    expect(isSmartPlaylist({ kind: "system_auto" })).toBe(false);
    expect(isSystemAutoPlaylist({ kind: "system_auto" })).toBe(true);
    expect(isSystemAutoPlaylist({ kind: "smart" })).toBe(false);
    expect(isStationList({ kind: "station_list" })).toBe(true);
    expect(isStationList({ kind: "custom" })).toBe(false);
  });

  it("maps each PlaylistKind to its UI capabilities", () => {
    expect(getPlaylistCapabilities("queue")).toMatchObject({
      isQueue: true,
      usesLocalSort: true,
      renamable: false,
      showsAutoContinue: true,
      canSaveAsCustom: true,
      showsGenreHeader: false,
      artworkStyle: "queue",
      refreshable: false,
      editableDefinition: null,
    });
    expect(getPlaylistCapabilities("custom")).toMatchObject({
      isQueue: false,
      renamable: true,
      canMakeActive: true,
      showsGenreHeader: true,
      artworkStyle: "mosaic",
      refreshable: false,
    });
    expect(getPlaylistCapabilities("smart")).toMatchObject({
      showsPopulationMode: true,
      showsGenreHeader: true,
      artworkStyle: "smart",
      refreshable: true,
      editableDefinition: "smart",
    });
    expect(getPlaylistCapabilities("station_list")).toMatchObject({
      syncsToDevices: false,
      showsStationUpdated: true,
      showsGenreHeader: false,
      artworkStyle: "mosaic",
      refreshable: true,
      editableDefinition: "station_list",
    });
    expect(getPlaylistCapabilities({ kind: "station_list", dynamic_enabled: false })).toMatchObject(
      {
        showsStationUpdated: false,
        showsGenreHeader: false,
        canMakeActive: false,
        refreshable: false,
        editableDefinition: null,
      },
    );
    expect(getPlaylistCapabilities("system_auto")).toMatchObject({
      canMakeActive: false,
      showsGenreHeader: true,
      artworkStyle: "mosaic",
      refreshable: false,
      editableDefinition: null,
    });
  });
});

describe("auto-playlist kind capabilities", () => {
  it("backs every materialized kind with a row and leaves the live ones without", () => {
    for (const kind of ["genre", "decade", "bpm", "artist_tag", "daypart", "language", "country"]) {
      expect(hasBackingRow(kind), kind).toBe(true);
      expect(hasFillMode(kind), kind).toBe(true);
    }
    for (const kind of ["missing_metadata", "missing_musicbrainz"]) {
      expect(hasBackingRow(kind), kind).toBe(true);
      expect(hasFillMode(kind), kind).toBe(false);
    }
    for (const kind of ["favourites", "recently_added", "most_played", "history"]) {
      expect(hasBackingRow(kind), kind).toBe(false);
      expect(hasFillMode(kind), kind).toBe(false);
    }
  });
});

describe("decade & diagnostic auto-playlist localization", () => {
  it("extracts short decade numbers for 1910-1999 and 4-digit numbers otherwise", () => {
    expect(extractDecadeNumber("1970s")).toBe("70");
    expect(extractDecadeNumber("decade:1980s")).toBe("80");
    expect(extractDecadeNumber("2000s")).toBe("2000");
    expect(extractDecadeNumber("2020s")).toBe("2020");
    expect(extractDecadeNumber("1900s")).toBe("1900");
    expect(extractDecadeNumber("invalid")).toBeNull();
  });

  it("localizes decade and diagnostic auto-playlist names across EN and FR", async () => {
    const prev = i18n.currentLocale;
    try {
      await i18n.setLocale("en-CA");
      expect(getDecadeDisplayLabel("1970s")).toBe("70s");
      expect(getDecadeDisplayLabel("2000s")).toBe("2000s");
      expect(
        getPlaylistDisplayName({
          name: "1970s",
          dynamic_enabled: true,
          dynamic_spec: "decade:1970s",
        }),
      ).toBe("70s");

      await i18n.setLocale("fr");
      expect(getDecadeDisplayLabel("1970s")).toBe("Années 70");
      expect(getDecadeDisplayLabel("2000s")).toBe("Années 2000");
      expect(
        getPlaylistDisplayName({
          name: "Missing Metadata",
          dynamic_enabled: true,
          dynamic_spec: "missingmeta",
        }),
      ).toBe("Métadonnées manquantes");
      expect(
        getPlaylistDisplayName({
          name: "Missing MusicBrainz ID",
          dynamic_enabled: true,
          dynamic_spec: "missingmbid",
        }),
      ).toBe("ID MusicBrainz manquant");
    } finally {
      await i18n.setLocale(prev);
    }
  });
});

describe("playlistArtistNames", () => {
  const song = (overrides: Partial<Song>): Song =>
    ({ id: 1, title: "Track", ...overrides }) as Song;

  it("deduplicates case-insensitively and sorts by track count descending, breaking ties by first appearance", () => {
    const songs = [
      song({ id: 1, artist: "Alpha" }),
      song({ id: 2, artist: "Beta" }),
      song({ id: 3, artist: "beta" }),
      song({ id: 4, artist: "Gamma" }),
      song({ id: 5, artist: "Gamma" }),
      song({ id: 6, artist: "gamma" }),
      song({ id: 7, artist: "Alpha" }),
    ];
    expect(playlistArtistNames(songs)).toEqual(["Gamma", "Alpha", "Beta"]);
  });

  it("prefers album_artist over artist, trims whitespace, and skips empty or live-stream entries", () => {
    const songs = [
      song({ id: 1, artist: "  " }),
      song({ id: 2, artist: "Olivia Rodrigo & Robert Smith", album_artist: "  Olivia Rodrigo  " }),
      song({ id: 3, artist: "Tinashe" }),
      song({ id: 4, artist: "Live Host", isLive: true }),
    ];
    expect(playlistArtistNames(songs)).toEqual(["Olivia Rodrigo", "Tinashe"]);
  });
});

describe("playInQueue", () => {
  it("plays songs in the Queue with the localized Queue name and navigates by default", async () => {
    const prev = i18n.currentLocale;
    const queuePl = {
      id: 42,
      name: "Queue",
      is_queue: true,
      created: 0,
      updated: 0,
      dynamic_enabled: false,
      track_count: 0,
    } as Playlist;
    try {
      await i18n.setLocale("fr");
      vi.spyOn(playlistsStore, "requireQueue").mockResolvedValue(queuePl);
      const setShuffle = vi.spyOn(playerStore, "setShuffleMode").mockResolvedValue();
      const playSongs = vi.spyOn(playerStore, "playSongs").mockResolvedValue();
      const selectPl = vi.spyOn(playlistsStore, "selectPlaylist").mockResolvedValue();
      const viewPl = vi.spyOn(navigationStore, "viewPlaylist").mockImplementation(() => {});

      await playInQueue([10, 20], 1, { clearShuffle: true });

      expect(setShuffle).toHaveBeenCalledWith("off");
      expect(playSongs).toHaveBeenCalledWith(
        [10, 20],
        1,
        42,
        undefined,
        getPlaylistDisplayName(queuePl),
      );
      expect(selectPl).toHaveBeenCalledWith(42);
      expect(viewPl).toHaveBeenCalledWith(42);
    } finally {
      vi.restoreAllMocks();
      await i18n.setLocale(prev);
    }
  });

  it("skips navigation and shuffle reset when navigate is false and clearShuffle is omitted", async () => {
    const queuePl = {
      id: 42,
      name: "Queue",
      is_queue: true,
      created: 0,
      updated: 0,
      dynamic_enabled: false,
      track_count: 0,
    } as Playlist;
    try {
      vi.spyOn(playlistsStore, "requireQueue").mockResolvedValue(queuePl);
      const setShuffle = vi.spyOn(playerStore, "setShuffleMode").mockResolvedValue();
      const playSongs = vi.spyOn(playerStore, "playSongs").mockResolvedValue();
      const selectPl = vi.spyOn(playlistsStore, "selectPlaylist").mockResolvedValue();
      const viewPl = vi.spyOn(navigationStore, "viewPlaylist").mockImplementation(() => {});

      await playInQueue([5], 0, { navigate: false });

      expect(setShuffle).not.toHaveBeenCalled();
      expect(playSongs).toHaveBeenCalledWith(
        [5],
        0,
        42,
        undefined,
        getPlaylistDisplayName(queuePl),
      );
      expect(selectPl).not.toHaveBeenCalled();
      expect(viewPl).not.toHaveBeenCalled();
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("does nothing when songIds is empty", async () => {
    const requireQueue = vi.spyOn(playlistsStore, "requireQueue");
    try {
      await playInQueue([]);
      expect(requireQueue).not.toHaveBeenCalled();
    } finally {
      vi.restoreAllMocks();
    }
  });
});
