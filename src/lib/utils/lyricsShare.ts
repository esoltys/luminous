// Picking an excerpt of a song's lyrics for the lyrics share card (#2590).

import { parseLrc } from "./lrc";

/** The most lines one lyrics card quotes: enough for a verse or chorus, and still a short excerpt. */
export const LYRICS_SHARE_MAX_LINES = 10;

export interface ShareableLyrics {
  /** Every quotable line in song order: no timestamps, no blank (instrumental-gap) lines. */
  lines: string[];
  /** Index into `lines` of the line being sung at the given position, or 0 when there isn't one. */
  startIndex: number;
}

/**
 * The lines of `lyricsText` (synced LRC or plain text, as `get_lyrics` returns it) that a
 * share card can quote, and where to start. For synced lyrics the start is the line being
 * sung at `positionMs` (with `userOffsetMs` applied the same way LyricsView applies it); in a
 * gap between lines it is the last line sung, and before the first line it is 0.
 */
export function shareableLyrics(
  lyricsText: string,
  positionMs: number | null = null,
  userOffsetMs = 0,
): ShareableLyrics {
  const synced = parseLrc(lyricsText, userOffsetMs).lines;
  if (synced.length > 0) {
    const lines: string[] = [];
    let startIndex = 0;
    for (const line of synced) {
      const text = line.text.trim();
      if (!text) continue;
      if (positionMs != null && positionMs >= line.timeMs) startIndex = lines.length;
      lines.push(text);
    }
    return { lines, startIndex };
  }
  const plain = lyricsText.replace(/^\[synced:false\]\n?/, "");
  return {
    lines: plain
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean),
    startIndex: 0,
  };
}

/**
 * The window of `count` lines starting at `start` in a list of `total`, moved and shortened
 * as needed to lie inside it: `count` is held to 1–{@link LYRICS_SHARE_MAX_LINES} (and to
 * `total`), and `start` is pulled back so the window never runs past the end.
 */
export function clampLyricsExcerpt(
  total: number,
  start: number,
  count: number,
): { start: number; count: number } {
  const max = Math.max(0, Math.min(total, LYRICS_SHARE_MAX_LINES));
  const n = max === 0 ? 0 : Math.min(max, Math.max(1, Math.round(count) || 1));
  const s = Math.max(0, Math.min(Math.round(start) || 0, total - n));
  return { start: s, count: n };
}

/**
 * The window that runs from line `anchor` to line `index` (either side of it) in a list of
 * `total`, as a Shift-click range selection. A range longer than
 * {@link LYRICS_SHARE_MAX_LINES} keeps the end at `anchor` and gives up the lines nearest `index`.
 */
export function extendLyricsExcerpt(
  total: number,
  anchor: number,
  index: number,
): { start: number; count: number } {
  const count = Math.min(LYRICS_SHARE_MAX_LINES, Math.abs(index - anchor) + 1);
  return clampLyricsExcerpt(total, index < anchor ? anchor - count + 1 : anchor, count);
}
