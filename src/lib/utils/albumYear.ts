export interface AlbumYearFields {
  year?: number | null;
  originalyear?: number | null;
}

function normalizeYear(value: number | null | undefined): number | null {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
}

/**
 * Returns the effective chronological year for an album:
 * `originalyear` when present and positive, falling back to `year`.
 */
export function getEffectiveAlbumYear(album: AlbumYearFields): number | null {
  return normalizeYear(album.originalyear) ?? normalizeYear(album.year);
}

/**
 * Returns the effective chronological year for sorting an album:
 * `originalyear` when present and positive, falling back to `year`.
 */
export function getAlbumSortYear(album: AlbumYearFields): number | null {
  return getEffectiveAlbumYear(album);
}

function compareNullableNumbers(a: number | null, b: number | null, asc: boolean): number {
  if (a === null && b === null) return 0;
  if (a === null) return 1;
  if (b === null) return -1;
  return asc ? a - b : b - a;
}

/**
 * Compares two albums by effective chronological year (`originalyear ?? year`),
 * placing undated albums last regardless of direction and breaking ties on
 * the release `year`.
 */
export function compareAlbumsByYear(a: AlbumYearFields, b: AlbumYearFields, asc = true): number {
  const primary = compareNullableNumbers(getAlbumSortYear(a), getAlbumSortYear(b), asc);
  if (primary !== 0) return primary;
  return compareNullableNumbers(normalizeYear(a.year), normalizeYear(b.year), asc);
}

/**
 * Formats an album's year for display:
 * - `"{originalyear} ({year})"` when both are set and differ
 * - `"{year}"` when only one is set or both are equal
 * - `""` when neither is set
 */
export function formatAlbumYear(album: AlbumYearFields): string {
  const orig = normalizeYear(album.originalyear);
  const rel = normalizeYear(album.year);

  if (orig !== null && rel !== null && orig !== rel) {
    return `${orig} (${rel})`;
  }
  const single = orig ?? rel;
  return single !== null ? String(single) : "";
}

/**
 * Formats an album name with its single effective release year (`originalyear ?? year`)
 * in parentheses:
 * - `"{album} ({year})"` when a valid year is present
 * - `"{album}"` when neither year is valid
 * - `""` when the album name is empty or whitespace-only
 */
export function formatAlbumWithYear(
  albumName: string | null | undefined,
  fields: AlbumYearFields,
): string {
  const trimmed = albumName?.trim();
  if (!trimmed) return "";
  const year = getEffectiveAlbumYear(fields);
  return year !== null ? `${trimmed} (${year})` : trimmed;
}
