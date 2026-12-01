export interface AlbumYearFields {
  year?: number | null;
  originalyear?: number | null;
}

function normalizeYear(value: number | null | undefined): number | null {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
}

/**
 * Returns the effective chronological year for sorting an album:
 * `originalyear` when present and positive, falling back to `year`.
 */
export function getAlbumSortYear(album: AlbumYearFields): number | null {
  return normalizeYear(album.originalyear) ?? normalizeYear(album.year);
}

/**
 * Compares two albums by effective chronological year (`originalyear ?? year`),
 * placing undated albums last regardless of direction and breaking ties on
 * the release `year`.
 */
export function compareAlbumsByYear(a: AlbumYearFields, b: AlbumYearFields, asc = true): number {
  const yearA = getAlbumSortYear(a);
  const yearB = getAlbumSortYear(b);

  if (yearA === null && yearB === null) return 0;
  if (yearA === null) return 1;
  if (yearB === null) return -1;

  if (yearA !== yearB) {
    return asc ? yearA - yearB : yearB - yearA;
  }

  const relA = normalizeYear(a.year);
  const relB = normalizeYear(b.year);
  if (relA === null && relB === null) return 0;
  if (relA === null) return 1;
  if (relB === null) return -1;
  return asc ? relA - relB : relB - relA;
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
