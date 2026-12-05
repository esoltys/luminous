import type { ColorCount } from "../utils/colorUtils";

/**
 * Synthetic album covers for Storybook and tests, chosen to cover the cases the
 * Dynamic Artwork theme finds hardest: near-white, near-black, a saturated
 * primary colour on each side of the lightness range, pastels, and a busy mix.
 *
 * Each cover is defined once, as the colour histogram the app builds from a
 * cover image (`extractColorsFromImage` quantizes a 40 x 40 sample to a 16-step
 * grid, then calls `buildExtractedColors`). Tests feed `counts` straight to
 * `buildExtractedColors`, since jsdom has no canvas; the visible cover is drawn
 * from the same counts, as horizontal bands sized by pixel count.
 */
export interface ArtworkFixture {
  id: string;
  name: string;
  counts: ColorCount[];
}

export const ARTWORK_FIXTURES: readonly ArtworkFixture[] = [
  {
    id: "near-white",
    name: "Near-white",
    counts: [
      { r: 240, g: 240, b: 240, count: 1200 },
      { r: 224, g: 224, b: 208, count: 300 },
      { r: 192, g: 176, b: 160, count: 100 },
    ],
  },
  {
    id: "near-black",
    name: "Near-black",
    counts: [
      { r: 16, g: 16, b: 16, count: 1300 },
      { r: 32, g: 32, b: 48, count: 250 },
      { r: 64, g: 48, b: 48, count: 50 },
    ],
  },
  {
    id: "saturated-red",
    name: "Saturated red",
    counts: [
      { r: 224, g: 16, b: 16, count: 1000 },
      { r: 160, g: 0, b: 0, count: 400 },
      { r: 240, g: 224, b: 224, count: 200 },
    ],
  },
  {
    id: "saturated-blue",
    name: "Saturated blue",
    counts: [
      { r: 16, g: 48, b: 240, count: 1000 },
      { r: 0, g: 16, b: 128, count: 400 },
      { r: 240, g: 240, b: 240, count: 200 },
    ],
  },
  {
    id: "pastel",
    name: "Pastel",
    counts: [
      { r: 240, g: 208, b: 224, count: 700 },
      { r: 208, g: 224, b: 240, count: 500 },
      { r: 224, g: 240, b: 208, count: 400 },
    ],
  },
  {
    id: "busy",
    name: "Busy mix",
    counts: [
      { r: 240, g: 192, b: 0, count: 400 },
      { r: 0, g: 160, b: 160, count: 400 },
      { r: 176, g: 0, b: 112, count: 300 },
      { r: 32, g: 32, b: 64, count: 300 },
      { r: 240, g: 240, b: 240, count: 200 },
    ],
  },
];

/** The fixture's cover as an SVG data URL: one band per colour, sized by its pixel count. */
export function artworkFixtureCoverUrl(fixture: ArtworkFixture): string {
  const total = fixture.counts.reduce((sum, c) => sum + c.count, 0);
  let y = 0;
  const bands = fixture.counts.map(({ r, g, b, count }) => {
    const height = (count / total) * 40;
    const band = `<rect x="0" y="${y}" width="40" height="${height}" fill="rgb(${r},${g},${b})"/>`;
    y += height;
    return band;
  });
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">${bands.join("")}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}
