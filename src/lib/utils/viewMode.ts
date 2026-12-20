import type { CollectionViewMode } from "../stores/prefs.svelte";

/**
 * Shared CSS grid track and gap classes for every collection grid using `CollectionViewMode`.
 * Kept alongside `COLLECTION_GRID_METRICS` so Tailwind's static class scanner can extract the
 * literal `minmax(...)` tokens while `VirtualCardGrid` reads the matching numbers in JS.
 */
export const COLLECTION_GRID_CLASS: Record<CollectionViewMode, string> = {
  cards: "grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-6",
  compact: "grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-3",
  rows: "grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-2",
};

/** Numeric grid track sizes (in px) for virtualized grids such as `VirtualCardGrid`. */
export const COLLECTION_GRID_METRICS: Record<
  CollectionViewMode,
  { minColumnWidth: number; gap: number }
> = {
  cards: { minColumnWidth: 180, gap: 24 },
  compact: { minColumnWidth: 120, gap: 12 },
  rows: { minColumnWidth: 280, gap: 8 },
};

/** Validates a persisted view-mode string, falling back to `"cards"` for unknown values. */
export function parseCollectionViewMode(value: string | undefined): CollectionViewMode {
  if (value === "compact" || value === "rows") return value;
  return "cards";
}
