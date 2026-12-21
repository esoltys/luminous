/**
 * `; `-delimited multi-value list convention shared with `songs.genre`/
 * `artist`/`album_artist`/`composer` on the backend — mirrors
 * `parse_multi_value`/`join_multi_value`/`MULTI_VALUE_DELIMITER` in
 * `src-tauri/src/models.rs`, the single source of truth for this format.
 */
export const MULTI_VALUE_DELIMITER = "; ";

/**
 * Splits a `songs.genre`/`artist`/`album_artist`/`composer`-style delimited
 * string into a clean, deduped list of individual values, trimming
 * whitespace and dropping empties.
 */
export function parseMultiValue(raw: string): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const part of raw.split(";")) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const key = trimmed.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(trimmed);
  }
  return result;
}

/**
 * The artist a song counts under for stats, exclusions and the mixes: the
 * album artist when set, else the first value of `artist`. Mirrors
 * `effective_artist_name` in `src-tauri/src/models.rs`, which owns the rule.
 */
export function effectiveArtist(
  albumArtist: string | null | undefined,
  artist: string | null | undefined,
): string | null {
  const album = albumArtist?.trim();
  if (album) return album;
  return parseMultiValue(artist ?? "")[0] ?? null;
}

/** Joins a value list back into the delimited form stored in `songs.genre`/`artist`/`album_artist`/`composer`. */
export function joinMultiValue(values: string[]): string {
  return values.join(MULTI_VALUE_DELIMITER);
}

/**
 * Splits a collection of `;`-delimited tag fields into a sorted,
 * case-insensitively deduplicated list of individual values (keeping
 * first-seen casing). Used to build autocomplete suggestion lists for
 * multi-value tag fields such as artist, album artist, and composer.
 */
export function collectUniqueValues(values: Iterable<string | null | undefined>): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of values) {
    if (!raw) continue;
    for (const part of parseMultiValue(raw)) {
      const key = part.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      result.push(part);
    }
  }
  return result.sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
}
