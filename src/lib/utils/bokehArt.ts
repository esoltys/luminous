import { createPrng } from "./covers";

/**
 * Generated placeholder art for an album, song or radio station that has no
 * cover image (#3239): two hues in a diagonal gradient with a few soft,
 * translucent circles, in the style of the user guide's demo library.
 *
 * The art is a pure function of a seed string, so the same item gets the same
 * picture on every launch and in every view. It is drawn by the browser from
 * one CSS `background-image` value, so it adds no image request and no extra
 * elements, and it is never written to disk or to a music file.
 */

const CIRCLES = 5;
/** Memoised by seed and scheme; cleared when it grows past this, so a library of
 * tens of thousands of albums cannot grow it without bound. */
const CACHE_LIMIT = 4000;
const cache = new Map<string, string>();

/** FNV-1a: a fast, well-spread 32-bit hash of a string. */
function hashSeed(seed: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

const hsl = (h: number, s: number, l: number, a?: number): string =>
  a === undefined
    ? `hsl(${Math.round(h)} ${s}% ${l}%)`
    : `hsl(${Math.round(h)} ${s}% ${l}% / ${a.toFixed(2)})`;

/**
 * The CSS `background-image` for `seed`. `light` picks a lighter palette so the
 * art keeps its contrast against a light theme's panels.
 */
export function bokehBackground(seed: string, light = false): string {
  const key = `${light ? "l" : "d"}|${seed}`;
  const hit = cache.get(key);
  if (hit) return hit;

  const rand = createPrng(hashSeed(seed));
  const hueA = rand() * 360;
  const hueB = (hueA + 40 + rand() * 90) % 360;
  const [lightA, lightB] = light ? [68, 52] : [38, 18];

  const layers: string[] = [];
  for (let i = 0; i < CIRCLES; i++) {
    const x = Math.round(rand() * 100);
    const y = Math.round(rand() * 100);
    const radius = 14 + Math.round(rand() * 26);
    const hue = rand() < 0.5 ? hueA : hueB;
    const l = light ? 70 + rand() * 18 : 55 + rand() * 25;
    // A soft edge: the circle holds its colour to 70% of its radius, then fades.
    layers.push(
      `radial-gradient(ellipse ${radius}% ${radius}% at ${x}% ${y}%, ${hsl(hue, 70, l, 0.34)} 0%, ${hsl(hue, 70, l, 0.26)} 70%, ${hsl(hue, 70, l, 0)} 100%)`,
    );
  }
  layers.push(`linear-gradient(135deg, ${hsl(hueA, 55, lightA)}, ${hsl(hueB, 60, lightB)})`);
  const css = layers.join(", ");

  if (cache.size >= CACHE_LIMIT) cache.clear();
  cache.set(key, css);
  return css;
}
