import { isLosslessFileType, type AlbumItem, type Song } from "../types";
import { compareAlbumsByYear } from "./albumYear";

/**
 * Matched case-insensitively: tag casing can drift across files/albums for the
 * same real-world artist (e.g. "The War On Drugs" vs "The War on Drugs"), and
 * the backend's artist grouping (get_artists/get_top_artists) already picks one
 * canonical casing to display — see issue #295.
 */
function sameArtist(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}

/**
 * An artist's albums, newest first. A blank name is the Unknown artist: the
 * albums with no artist.
 */
export function getArtistAlbums(albums: AlbumItem[], name: string | null): AlbumItem[] {
  if (name === null) return [];
  return albums
    .filter((a) => sameArtist(a.artist ?? "", name))
    .sort((a, b) => compareAlbumsByYear(a, b, false));
}

/**
 * An artist's songs, matched by either album_artist or (per-track) artist.
 * A blank name matches only songs with neither.
 */
export function getArtistSongs(songs: Song[], name: string | null): Song[] {
  if (name === null) return [];
  if (!name.trim()) return songs.filter((s) => !s.album_artist && !s.artist);
  return songs.filter(
    (s) =>
      (s.album_artist && sameArtist(s.album_artist, name)) ||
      (s.artist && sameArtist(s.artist, name)),
  );
}

/**
 * Track number for a song row: "{disc}-{track}" (e.g. "1-1", "2-1") once the
 * *release* spans more than one disc — including its disc-1 tracks, so
 * numbering reads consistently across the whole release — otherwise just
 * the track number, falling back to the row's 1-based list position when
 * the track tag itself is missing. `discCount` is the release's total disc
 * count (not this song's own disc field), e.g. AlbumItem.disc_count.
 */
export function formatTrackNumber(
  track: number | null | undefined,
  disc: number | null | undefined,
  discCount: number,
  fallbackIndex: number,
): string {
  const trackNum = track !== undefined && track !== null ? track : fallbackIndex + 1;
  if (discCount > 1) {
    return `${disc ?? 1}-${trackNum}`;
  }
  return String(trackNum);
}

/** The Format column's label for a file type. */
export function formatLabel(filetype: Song["filetype"] | null | undefined): string {
  return filetype ? filetype.toUpperCase() : "—";
}

type AlbumTrack = Pick<Song, "filetype" | "disc" | "disc_subtitle" | "track">;

function compareDiscTrack(a: AlbumTrack, b: AlbumTrack): number {
  return (a.disc ?? 1) - (b.disc ?? 1) || (a.track ?? 0) - (b.track ?? 0);
}

/**
 * A release's tracks as its page lists them: by format (alphabetically, so an
 * album held in two formats lists each whole), then disc, then track.
 */
export function inAlbumOrder<T extends AlbumTrack>(songs: T[]): T[] {
  return [...songs].sort(
    (a, b) =>
      formatLabel(a.filetype).localeCompare(formatLabel(b.filetype)) || compareDiscTrack(a, b),
  );
}

/** A release's tracks as they play: by disc then track, whatever their format. */
export function inDiscTrackOrder<T extends AlbumTrack>(songs: T[], ascending = true): T[] {
  return [...songs].sort((a, b) => (ascending ? compareDiscTrack(a, b) : compareDiscTrack(b, a)));
}

type CopyTrack = AlbumTrack &
  Pick<
    Song,
    "id" | "title" | "bitdepth" | "samplerate" | "bitrate" | "unavailable" | "not_included"
  >;

/** Files sharing this key hold the same song. An untitled file is never a copy. */
function songKey(song: CopyTrack): string {
  const title = song.title?.trim().replace(/\s+/g, " ").toLowerCase();
  return title ? JSON.stringify([song.disc ?? 1, song.track ?? null, title]) : `id ${song.id}`;
}

/** Positive when `a` is the better file to play. */
function compareCopies(a: CopyTrack, b: CopyTrack): number {
  const usable = (s: CopyTrack) => Number(!s.unavailable && !s.not_included);
  const lossless = (s: CopyTrack) => Number(isLosslessFileType(s.filetype));
  return (
    usable(a) - usable(b) ||
    lossless(a) - lossless(b) ||
    (a.bitdepth ?? 0) - (b.bitdepth ?? 0) ||
    (a.samplerate ?? 0) - (b.samplerate ?? 0) ||
    (a.bitrate ?? 0) - (b.bitrate ?? 0)
  );
}

/**
 * `songs` with each song held in several formats reduced to one format: that of
 * `chosen` for its own song, else that of the best file. Files of the same
 * format all stay. A song sits where its first copy was listed.
 */
export function oneCopyPerSong<T extends CopyTrack>(songs: T[], chosen?: T): T[] {
  const copies = new Map<string, T[]>();
  for (const song of songs) {
    const key = songKey(song);
    const group = copies.get(key);
    if (group) group.push(song);
    else copies.set(key, [song]);
  }
  return [...copies.values()].flatMap((group) => {
    const winner =
      group.find((s) => s.id === chosen?.id) ??
      group.reduce((best, s) => (compareCopies(s, best) > 0 ? s : best));
    return group.filter((s) => s.filetype === winner.filetype);
  });
}

/** What playing or adding a whole album takes from its files, in album order. */
export function albumSongsToQueue<T extends CopyTrack>(songs: T[]): T[] {
  return oneCopyPerSong(inDiscTrackOrder(songs)).filter((s) => !s.not_included);
}

/** A heading above a run of tracks: what tells it apart from the other runs. */
export interface AlbumHeading {
  /** Null when every track has the same format. */
  format: string | null;
  /** Null for a single disc without a subtitle. */
  disc: number | null;
  subtitle: string | null;
}

/**
 * Where each format and disc starts in tracks listed by {@link inAlbumOrder}:
 * maps a track's index to its heading. A disc's subtitle is the first one any
 * of its tracks carries. Empty for one format on one unsubtitled disc, so an
 * ordinary album gets no headings.
 */
export function albumHeadings(songs: AlbumTrack[]): Map<number, AlbumHeading> {
  const manyFormats = new Set(songs.map((s) => formatLabel(s.filetype))).size > 1;
  const manyDiscs =
    new Set(songs.map((s) => s.disc ?? 1)).size > 1 || songs.some((s) => s.disc_subtitle?.trim());
  const headings = new Map<number, AlbumHeading>();
  if (!manyFormats && !manyDiscs) return headings;
  let currentKey = "";
  let current: AlbumHeading | null = null;
  songs.forEach((song, index) => {
    const format = manyFormats ? formatLabel(song.filetype) : null;
    const disc = manyDiscs ? (song.disc ?? 1) : null;
    const subtitle = song.disc_subtitle?.trim() || null;
    const key = `${format}/${disc}`;
    if (!current || key !== currentKey) {
      currentKey = key;
      current = { format, disc, subtitle };
      headings.set(index, current);
    } else if (!current.subtitle && subtitle) {
      current.subtitle = subtitle;
    }
  });
  return headings;
}

export type ReleaseCategory = "single" | "ep" | "album";

const EP_MAX_DURATION_NANOSEC = 30 * 60 * 1_000_000_000;

/**
 * Canonical release category for an album: "single" (1 track), else "ep"
 * (under 30 minutes) or "album" (30+ minutes) — EP/Album is a duration split,
 * not a track-count or disc-count one.
 */
export function classifyRelease(
  trackCount: number,
  totalDurationNanosec: number | null | undefined,
): ReleaseCategory {
  if (trackCount === 1) return "single";
  if ((totalDurationNanosec ?? 0) < EP_MAX_DURATION_NANOSEC) return "ep";
  return "album";
}

const GRADIENTS = [
  "from-indigo-600 to-purple-600",
  "from-rose-600 to-orange-600",
  "from-emerald-600 to-teal-600",
  "from-cyan-600 to-blue-600",
  "from-amber-600 to-red-600",
];

/** Deterministic fallback gradient for an artist/playlist with no cover art. */
export function getArtistGradient(name: string | null): string {
  if (!name) return "from-purple-900 to-indigo-900";
  let hash = 0;
  for (let i = 0; i < name.length; i++) {
    hash = name.charCodeAt(i) + ((hash << 5) - hash);
  }
  const index = Math.abs(hash) % GRADIENTS.length;
  return GRADIENTS[index];
}
