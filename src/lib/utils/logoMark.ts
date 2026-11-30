/**
 * Geometry of the Luminous mark, in its own 200×200 units: the one place the reactive logo
 * (`ReactiveLogoBrand.svelte`) and the voxel logo (`voxelLogoEngine.ts`) get its shapes from.
 * It mirrors docs/luminous-mark.svg (the app icon); `logoMark.test.ts` fails if they drift.
 *
 * From the bottom up: a black disc, a gold ring, the indigo swoosh and the white dot that caps
 * the swoosh's upper end.
 */

export const MARK_CENTER = 100;
export const DISC_R = 92;
export const RING_R = 89;
export const RING_WIDTH = 13.54;
export const DOT_X = 144.39;
export const DOT_Y = 64.59;
export const DOT_R = 15.22;

export const MARK_COLORS = {
  disc: "#000000",
  ring: "#FFB648",
  swoosh: "#626FE8",
  dot: "#FFFFFF",
} as const;

/** Absolute M, L, C and Z commands only: `swooshDistance` reads nothing else. */
export const SWOOSH_PATH =
  "M136.002,162.357C133.93,163.303 127.855,166.552 123.569,168.036C119.284,169.521 114.777,170.617 110.288,171.265C105.799,171.913 101.166,172.137 96.636,171.925C92.105,171.713 87.513,171.057 83.105,169.993C78.696,168.929 74.311,167.417 70.182,165.539C66.054,163.661 62.034,161.348 58.335,158.724C54.636,156.099 51.125,153.068 47.988,149.792C44.852,146.516 41.977,142.876 39.516,139.066C37.055,135.256 34.92,131.139 33.224,126.933C31.527,122.727 30.208,118.28 29.337,113.829C28.466,109.378 28.011,104.762 27.997,100.226C27.983,95.691 28.409,91.072 29.252,86.616C30.095,82.159 31.385,77.704 33.055,73.488C34.726,69.271 36.835,65.14 39.272,61.315C41.708,57.489 44.56,53.832 47.676,50.536C50.792,47.24 54.284,44.187 57.966,41.539C61.649,38.892 65.654,36.554 69.771,34.65C73.887,32.745 78.263,31.207 82.665,30.115C87.067,29.023 91.654,28.338 96.183,28.098C100.713,27.858 105.347,28.052 109.84,28.672C114.333,29.292 118.846,30.359 123.141,31.817C127.436,33.274 131.667,35.175 135.609,37.418C139.551,39.661 143.346,42.327 146.793,45.275C150.241,48.222 154.709,53.465 156.292,55.103L132.494,74.083C131.715,72.98 129.604,69.527 127.819,67.465C126.035,65.403 123.995,63.439 121.785,61.713C119.575,59.987 117.128,58.412 114.557,57.109C111.986,55.807 109.208,54.703 106.36,53.899C103.511,53.096 100.494,52.534 97.467,52.287C94.44,52.04 91.292,52.07 88.197,52.418C85.102,52.767 81.941,53.418 78.896,54.378C75.852,55.337 72.801,56.614 69.93,58.178C67.058,59.742 64.243,61.625 61.665,63.76C59.086,65.895 56.629,68.339 54.458,70.989C52.288,73.639 50.3,76.575 48.641,79.66C46.981,82.745 45.562,86.08 44.501,89.501C43.44,92.921 42.669,96.544 42.273,100.181C41.878,103.819 41.814,107.602 42.128,111.326C42.442,115.049 43.116,118.853 44.157,122.523C45.199,126.193 46.617,129.872 48.375,133.344C50.134,136.817 52.271,140.224 54.708,143.359C57.146,146.493 59.949,149.488 62.999,152.15C66.048,154.813 69.436,157.264 73.005,159.335C76.574,161.405 80.44,163.198 84.412,164.575C88.384,165.953 92.599,166.994 96.838,167.599C101.077,168.205 105.492,168.427 109.847,168.21C114.202,167.992 118.657,167.357 122.966,166.295C127.275,165.233 133.579,162.58 135.702,161.837L136.002,162.357Z";

// How far the music moves each part, from silence to full level.
/** The ring's stroke width. At its widest it still clears the swollen swoosh. */
export const RING_WIDTH_RANGE = [5, 21] as const;
/** How far the swoosh swells beyond its outline on every side. */
export const SWOOSH_SWELL = 4;
/** Radius of the reactive logo's burst halo around the dot; the voxel logo uses a tighter one. */
export const HALO_R_RANGE = [16, 39] as const;

/** Straight segments per curve: the longest curve is under 10 units, so error stays invisible. */
const CURVE_STEPS = 4;

/** The swoosh's outline as a closed polygon of [x0, y0, x1, y1, …]. */
function flattenSwoosh(): number[] {
  const points: number[] = [];
  let x = 0;
  let y = 0;
  for (const [, command, args] of SWOOSH_PATH.matchAll(/([MLC])([^MLCZ]*)/g)) {
    const n = args
      .split(/[\s,]+/)
      .filter(Boolean)
      .map(Number);
    if (command !== "C") {
      [x, y] = n;
      points.push(x, y);
      continue;
    }
    for (let at = 0; at + 6 <= n.length; at += 6) {
      const [x1, y1, x2, y2, x3, y3] = n.slice(at, at + 6);
      for (let step = 1; step <= CURVE_STEPS; step++) {
        const t = step / CURVE_STEPS;
        const u = 1 - t;
        points.push(
          u * u * u * x + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t * t * t * x3,
          u * u * u * y + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t * t * t * y3,
        );
      }
      x = x3;
      y = y3;
    }
  }
  return points;
}

let outline: number[] | null = null;

/** Distance from (`x`, `y`) to the swoosh: 0 inside it, else to the nearest point of its edge. */
export function swooshDistance(x: number, y: number): number {
  const p = (outline ??= flattenSwoosh());
  let inside = false;
  let nearest = Infinity;
  for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2) {
    const ax = p[j];
    const ay = p[j + 1];
    const dx = p[i] - ax;
    const dy = p[i + 1] - ay;
    // Even-odd crossing of a ray towards +x.
    if (ay > y !== p[i + 1] > y && x < ax + ((y - ay) / dy) * dx) inside = !inside;
    const length = dx * dx + dy * dy;
    const t = length > 0 ? Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / length)) : 0;
    nearest = Math.min(nearest, Math.hypot(x - ax - t * dx, y - ay - t * dy));
  }
  return inside ? 0 : nearest;
}
