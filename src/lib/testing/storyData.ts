/**
 * Sample library items for Storybook stories, shared so a card and its compact
 * row form show the same data. Artwork is never reachable without a backend,
 * so every item renders its placeholder art.
 */
import type { AlbumItem, ArtistItem, Playlist, RadioDirectoryStation, Song } from "../types";

/**
 * An album with an embedded cover, so CoverArt asks the backend for it
 * (get_cover_art_uri); the shared fixtures answer "no cover".
 */
export const sampleAlbum: AlbumItem = {
  artist: "Boards of Canada",
  album: "Music Has the Right to Children",
  year: 1998,
  track_count: 17,
  disc_count: 1,
  art_embedded: true,
  art_automatic: null,
  art_manual: null,
  sample_song_id: 1,
  rating: -1,
  total_duration_nanosec: 0,
};

export const sampleArtist: ArtistItem = {
  name: "Boards of Canada",
  album_count: 3,
  song_count: 52,
  genre: "Electronic",
  portrait_uri: null,
  band_logo_uri: null,
  fanart_uri: null,
};

function artistAlbum(album: string, year: number): AlbumItem {
  return {
    artist: sampleArtist.name,
    album,
    year,
    track_count: 17,
    disc_count: 1,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    rating: -1,
    total_duration_nanosec: 0,
  };
}

/** The albums behind sampleArtist's counts. */
export const sampleArtistAlbums: AlbumItem[] = [
  artistAlbum("Music Has the Right to Children", 1998),
  artistAlbum("Geogaddi", 2002),
  artistAlbum("The Campfire Headphase", 2005),
];

export const samplePlaylist: Playlist = {
  id: 7,
  name: "Late night drives",
  dynamic_enabled: false,
  created: 1_767_225_600,
  updated: 1_767_225_600,
  track_count: 42,
  is_queue: false,
  kind: "custom",
};

/** A station with no favicon, so cards show their broadcast placeholder. */
export const sampleStation: RadioDirectoryStation = {
  stationuuid: "9617a958-0601-11e8-ae97-52543be04c81",
  name: "Radio Paradise Main Mix",
  urlResolved: "https://stream.radioparadise.com/flac",
  homepage: "https://radioparadise.com/",
  favicon: "",
  tags: "eclectic,rock,world",
  country: "United States",
  countrycode: "US",
  language: "english",
  codec: "FLAC",
  bitrate: 0,
  hls: false,
  votes: 12000,
  clickcount: 900,
  lastcheckok: true,
  changeuuid: "",
  updatedAt: 1_767_225_600,
  playable: true,
  reducedQuality: false,
};

/** A song from sampleAlbum, as the player and pinned-song cards show it. */
export const sampleSong: Song = {
  id: 42,
  source: "local_file",
  filetype: "FLAC",
  path: "/music/boards-of-canada/roygbiv.flac",
  title: "Roygbiv",
  artist: "Boards of Canada",
  album: "Music Has the Right to Children",
  album_artist: "Boards of Canada",
  composer: "",
  genre: "Electronic",
  track: 9,
  disc: 1,
  year: 1998,
  compilation: false,
  length_nanosec: 151_000_000_000,
  beginning_nanosec: 0,
  end_nanosec: 151_000_000_000,
  rating: 4,
  playcount: 12,
  skipcount: 0,
  art_embedded: false,
  art_unset: false,
  unavailable: false,
  loved: 0,
  is_instrumental: true,
  not_included: false,
  isLive: false,

  bpm_detected: false,

  key_detected: false,
};

/** Fixed loudness envelope (0-255) for waveform seek bar stories. */
const sampleWaveform: number[] = Array.from({ length: 200 }, (_, i) => {
  const t = i / 199;
  const envelope = Math.min(1, t * 6) * Math.min(1, (1 - t) * 4);
  return Math.round(255 * (0.25 + 0.7 * envelope * (0.6 + 0.4 * Math.abs(Math.sin(i * 0.9)))));
});

const sampleLibrarySongs: Song[] = [
  sampleSong,
  {
    ...sampleSong,
    id: 43,
    path: "/music/boards-of-canada/aquarius.flac",
    title: "Aquarius",
    track: 7,
    length_nanosec: 358_000_000_000,
    end_nanosec: 358_000_000_000,
    playcount: 8,
  },
  {
    ...sampleSong,
    id: 44,
    path: "/music/tycho/awake.flac",
    title: "Awake",
    artist: "Tycho",
    album: "Awake",
    album_artist: "Tycho",
    track: 1,
    year: 2014,
    length_nanosec: 283_000_000_000,
    end_nanosec: 283_000_000_000,
    playcount: 15,
    rating: 5,
    loved: 1,
  },
  {
    ...sampleSong,
    id: 45,
    path: "/music/jon-hopkins/emerald-rush.flac",
    title: "Emerald Rush",
    artist: "Jon Hopkins",
    album: "Singularity",
    album_artist: "Jon Hopkins",
    track: 2,
    year: 2018,
    length_nanosec: 336_000_000_000,
    end_nanosec: 336_000_000_000,
    playcount: 6,
  },
];

const sampleLibraryAlbums: AlbumItem[] = [
  sampleAlbum,
  {
    artist: "Tycho",
    album: "Awake",
    year: 2014,
    track_count: 8,
    disc_count: 1,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    sample_song_id: 44,
    rating: 5,
    total_duration_nanosec: 2_200_000_000_000,
  },
  {
    artist: "Jon Hopkins",
    album: "Singularity",
    year: 2018,
    track_count: 9,
    disc_count: 1,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    sample_song_id: 45,
    rating: -1,
    total_duration_nanosec: 3_700_000_000_000,
  },
];

const sampleLibraryArtists: ArtistItem[] = [
  sampleArtist,
  {
    name: "Tycho",
    album_count: 4,
    song_count: 36,
    genre: "Electronic",
    portrait_uri: null,
    band_logo_uri: null,
    fanart_uri: null,
  },
  {
    name: "Jon Hopkins",
    album_count: 5,
    song_count: 48,
    genre: "Electronic",
    portrait_uri: null,
    band_logo_uri: null,
    fanart_uri: null,
  },
];

const sampleLibraryPlaylists: Playlist[] = [
  {
    id: 1,
    name: "Queue",
    dynamic_enabled: false,
    created: 0,
    updated: 0,
    track_count: sampleLibrarySongs.length,
    is_queue: true,
    kind: "queue",
  },
  samplePlaylist,
];

/**
 * Populated library IPC replies for full-shell stories, so views and panels
 * render realistic content instead of the empty-library state.
 */
export const sampleLibraryIpc: Record<string, unknown> = {
  get_library_snapshot: {
    songs: sampleLibrarySongs,
    albums: sampleLibraryAlbums,
    artists: sampleLibraryArtists,
    total_songs: sampleLibrarySongs.length,
  },
  get_library_stats: {
    song_count: sampleLibrarySongs.length,
    album_count: sampleLibraryAlbums.length,
    artist_count: sampleLibraryArtists.length,
    total_duration_nanosec: sampleLibrarySongs.reduce((sum, s) => sum + (s.length_nanosec ?? 0), 0),
  },
  get_songs: sampleLibrarySongs,
  get_recently_added_songs: sampleLibrarySongs,
  get_recently_played_songs: sampleLibrarySongs,
  get_most_played_songs: sampleLibrarySongs,
  get_favourite_songs: sampleLibrarySongs.filter((s) => s.loved > 0),
  get_playlists: sampleLibraryPlaylists,
  get_playlist_tracks: sampleLibrarySongs,
  get_recently_added: sampleLibraryAlbums.map((album) => ({ type: "album" as const, album })),
  get_featured_albums: sampleLibraryAlbums.map((album) => ({ type: "album" as const, album })),
  get_top_albums: sampleLibraryAlbums.map((album, index) => ({
    album,
    rank: index + 1,
    previous_rank: null,
    peak_rank: index + 1,
    weeks_on_chart: 2,
    movement: "new" as const,
    period_start: 1_767_225_600,
  })),
  get_waveform_data: sampleWaveform,
};
