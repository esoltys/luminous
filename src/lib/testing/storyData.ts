/**
 * Sample library items for Storybook stories, shared so a card and its compact
 * row form show the same data. Artwork is never reachable without a backend,
 * so every item renders its placeholder art.
 */
import type { AlbumItem, ArtistItem, Playlist, RadioDirectoryStation } from "../types";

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
