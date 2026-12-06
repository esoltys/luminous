/**
 * The appearances the axe checks run every story under (`bun run test:a11y`,
 * vitest.storybook.config.ts). Each entry becomes one Vitest project whose
 * toolbar globals are pinned through appearance.ts, so stories never know
 * about the matrix.
 *
 * Plain data with no imports: the Vitest config loads this in Node, where the
 * theme store (a .svelte.ts module) can't be imported. scripts/a11y-matrix.test.ts
 * keeps `theme` values in step with the Theme toolbar.
 */

export interface A11yAppearance {
  /** Vitest project name, used with `--project`. */
  name: string;
  /** Theme toolbar value (appearance.ts). */
  theme: string;
  /** Artwork fixture id, only with the Luminous theme. */
  artwork?: string;
  reducedMotion: "full" | "reduce";
}

/**
 * Every appearance runs with motion reduced (the toolbar global plus the
 * emulated media query), so a theme crossfade or entrance animation can't
 * leave text mid-fade when axe measures contrast. axe has no motion rules;
 * the one full-motion run catches content that only renders with motion on.
 */
export const A11Y_APPEARANCES: A11yAppearance[] = [
  { name: "a11y:system-light", theme: "system-light", reducedMotion: "reduce" },
  { name: "a11y:system-dark", theme: "system-dark", reducedMotion: "reduce" },
  { name: "a11y:system-dark-full-motion", theme: "system-dark", reducedMotion: "full" },
  // `bun run test:a11y:all-themes` adds the rest. Luminous runs with the
  // lightest and darkest covers, the two ends of its contrast clamp.
  {
    name: "a11y:luminous-near-white",
    theme: "dynamic-artwork",
    artwork: "near-white",
    reducedMotion: "reduce",
  },
  {
    name: "a11y:luminous-near-black",
    theme: "dynamic-artwork",
    artwork: "near-black",
    reducedMotion: "reduce",
  },
  ...[
    "ruby-red",
    "nordic-blue",
    "retro-amber",
    "metallic",
    "sabrina",
    "terminal-green",
    "driftwood",
    "foxglove",
  ].map((theme): A11yAppearance => ({ name: `a11y:${theme}`, theme, reducedMotion: "reduce" })),
];

/** The appearances `bun run test:a11y` and CI run: System light and dark, and dark with motion on. */
export const A11Y_DEFAULT_PROJECTS = [
  "a11y:system-light",
  "a11y:system-dark",
  "a11y:system-dark-full-motion",
];
