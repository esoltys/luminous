import { invoke } from "@tauri-apps/api/core";
import { getCoverArtUrl, resolveArtUrl } from "../types";
import type { Song } from "../types";
import {
  hexToRgb,
  rgbToHex,
  pickAccessibleOnColor,
  clampForContrast,
  mixHex,
  ensureLightnessSeparation,
  calculateContrastRatio,
  isLightColor,
  rgbToHsl,
  hslToRgb,
  quantizeMedianCut,
  extractArchetypes,
  checkWcagCompliance,
  generatePaletteFromSeed,
  type ColorCount,
} from "../utils/colorUtils";
import { LIGHTNESS_STEP } from "../constants";
import { prefersReducedMotion } from "../utils/motion";
import { addonsStore, type AddonsStore, type AddonTheme, type AppArea } from "./addons.svelte";
import { addonFrameUrl } from "../utils/addonBridge";
import { ADDON_CATALOG } from "../addons/catalog";
import { createEventScope } from "../utils/eventScope";

const MAX_READABILITY_ADJUST_STEPS = 30;

export interface ThemeColors {
  "bg-main": string;
  "bg-sidebar": string;
  "bg-playerbar": string;
  "color-accent": string;
  "color-accent-hover": string;
  "color-text-primary": string;
  "color-text-secondary": string;
  "color-border": string;
}

export interface Theme {
  id: string;
  name: string;
  colors: ThemeColors;
  isCustom?: boolean;
}

export interface ExtractedColors {
  vibrant?: string;
  lightVibrant?: string;
  darkVibrant?: string;
  muted?: string;
  lightMuted?: string;
  darkMuted?: string;
  isLight?: boolean;
  primary: string;
  sidebar: string;
  playerbar: string;
  accent: string;
  accentHover: string;
  border: string;
}

/**
 * Indigo, the Luminous UI accent (badges, buttons, sliders, active states). The fixed
 * Indigo/Gold brand colors in app-icon.svg belong to the app mark, not the theme. Against the
 * dark canvas it clears WCAG 1.4.11's 3:1 non-text threshold; accent-colored *text* is lifted
 * to 4.5:1 separately via clampForContrast().
 */
const LUMINOUS_ACCENT = "#4f5bd5";

/**
 * "System" auto-theme: adapts to the OS light/dark preference. Panels
 * (sidebar, player bar, top nav) get a "glass" treatment via
 * backdrop-filter blur/saturate plus a tonal step from the canvas, applied
 * in app.css's .glass-surface class. Colors here stay fully opaque hex
 * (not rgba) on purpose — native <input type="color"> swatches in the
 * theme builder can't represent alpha, so translucent values would
 * silently break editing.
 */
export const LUMINOUS_DARK_COLORS: ThemeColors = {
  "bg-main": "#191918",
  "bg-sidebar": "#222220",
  "bg-playerbar": "#2a2a27",
  "color-accent": LUMINOUS_ACCENT,
  "color-accent-hover": "#626fe8",
  "color-text-primary": "#f1f3f8",
  "color-text-secondary": "#a6adc4",
  "color-border": "#4f5bd5",
};

export const LUMINOUS_LIGHT_COLORS: ThemeColors = {
  "bg-main": "#eee9df",
  "bg-sidebar": "#e5e0d4",
  "bg-playerbar": "#e5e0d4",
  "color-accent": LUMINOUS_ACCENT,
  "color-accent-hover": "#3a45b0",
  "color-text-primary": "#16181d",
  "color-text-secondary": "#5a6072",
  "color-border": "#4f5bd5",
};

const HEX6 = /^#[0-9a-f]{6}$/i;

/**
 * Returns `colors` with every key it leaves out or blank taken from the
 * Luminous dark palette. Add-on manifests and stored custom themes aren't
 * checked key by key, so this is where the full set is guaranteed: readers of
 * `themeStore.resolvedColors` (visualizers, the waveform) need no fallbacks.
 */
function completeColors(colors: Partial<ThemeColors>): ThemeColors {
  const complete = { ...LUMINOUS_DARK_COLORS };
  for (const key of Object.keys(complete) as (keyof ThemeColors)[]) {
    const value = colors[key];
    if (typeof value === "string" && value.trim()) complete[key] = value;
  }
  return complete;
}

/**
 * Returns `colors` with its text colours swapped for a readable Luminous
 * pair when they fail WCAG AA against any of the three surfaces. The theme
 * builder has no text-colour pickers, so a theme started from a dark theme
 * (light text) would otherwise stay light-on-light after the user picks light
 * backgrounds. Text colours that already pass (e.g. an imported theme's) are
 * left alone.
 */
export function withReadableText(colors: ThemeColors): ThemeColors {
  const surfaces = [colors["bg-main"], colors["bg-sidebar"], colors["bg-playerbar"]];
  if (!surfaces.every((c) => HEX6.test(c))) return colors;
  const passes = (text: string) =>
    HEX6.test(text) && surfaces.every((bg) => checkWcagCompliance(text, bg).wcagAA);
  if (passes(colors["color-text-primary"]) && passes(colors["color-text-secondary"])) return colors;

  const light = LUMINOUS_LIGHT_COLORS;
  const dark = LUMINOUS_DARK_COLORS;
  const [first, second] = isLightColor(colors["bg-main"]) ? [light, dark] : [dark, light];
  const pair =
    [first, second].find(
      (p) => passes(p["color-text-primary"]) && passes(p["color-text-secondary"]),
    ) ?? first;
  return {
    ...colors,
    "color-text-primary": pair["color-text-primary"],
    "color-text-secondary": pair["color-text-secondary"],
  };
}

/** Blends a hex color toward white (factor > 0) or black (factor < 0). */
export function blendToward(hex: string, target: 0 | 255, amount: number): string {
  const rgb = hexToRgb(hex);
  const mix = (c: number) => Math.round(c + (target - c) * amount);
  return rgbToHex(mix(rgb.r), mix(rgb.g), mix(rgb.b));
}

/**
 * Derives an rgba() string from an opaque hex color for glass-panel
 * rendering only. The "official" ThemeColors stay opaque hex everywhere
 * else (native <input type="color"> swatches, contrast tests, "Import
 * Active Colors") — alpha is applied here, one level removed, purely for
 * the .glass-surface CSS custom properties so it can never reach a color
 * picker's bound value.
 */
export function hexToRgbaString(hex: string, alpha: number): string {
  const { r, g, b } = hexToRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** Glass panel tint alpha: dark themes 0.5, light themes 0.6. */
export function glassAlpha(isDark: boolean): number {
  return isDark ? 0.5 : 0.6;
}

/**
 * Opacity for the PlayDock's ambient artwork glow layer behind `footer.glass-surface`.
 * Paired with `resolveDockGlowColors` lightness bounds so the outer halo stays
 * pronounced while dock text inside `footer.glass-surface` remains readable.
 */
export function dockGlowOpacity(isDark: boolean): number {
  return isDark ? 0.55 : 0.35;
}

/** Max HSL lightness in dark themes / min HSL lightness in light themes for dock glow. */
export const DOCK_GLOW_DARK_MAX_L = 0.55;
export const DOCK_GLOW_LIGHT_MIN_L = 0.75;

/**
 * Resolves the palette for the PlayDock's ambient glow SVG: uses the playing
 * cover's extracted archetypes when available, falling back to the active
 * theme's accent when no cover is present, and clamping lightness to the
 * theme polarity so translucent dock text stays WCAG AA readable.
 */
export function resolveDockGlowColors(
  artworkColors: ExtractedColors | null,
  fallbackAccent: string,
  isDark: boolean,
): string[] {
  const raw = artworkColors
    ? [
        artworkColors.vibrant,
        artworkColors.darkVibrant,
        artworkColors.lightVibrant,
        artworkColors.muted,
      ].filter((c): c is string => !!c)
    : [];
  const palette = raw.length > 0 ? raw : [artworkColors?.accent ?? fallbackAccent];

  return palette.map((hex) => {
    const { r, g, b } = hexToRgb(hex);
    const hsl = rgbToHsl(r, g, b);
    const clampedL = isDark
      ? Math.min(hsl.l, DOCK_GLOW_DARK_MAX_L)
      : Math.max(hsl.l, DOCK_GLOW_LIGHT_MIN_L);
    const out = hslToRgb(hsl.h, hsl.s, clampedL);
    return rgbToHex(out.r, out.g, out.b);
  });
}

/**
 * The chrome acrylic recipe's `saturate()` factor. app.css spells it in
 * `--acrylic-chrome-filter`; themeStore.test.ts fails if the two disagree.
 */
export const CHROME_SATURATION = 1.8;

/**
 * Opaque equivalent of a .glass-surface panel whose only backdrop is the
 * flat bg-main canvas (sidebar, top nav, right panel — none of them ever
 * overlap other content): `blur(20px)` of a flat color is that same color,
 * so the panel's visible result is exactly the translucent tint composited
 * over the chrome recipe's saturation of bg-main. Painting that as a solid color keeps
 * the look while dropping backdrop-filter from those panels, which was
 * re-rasterized whenever anything nearby repainted (main-view hover
 * effects, the playbar spectrum) and showed up as
 * banding/pulsing in the sidebar.
 */
export function flatGlassColor(
  tintHex: string,
  alpha: number,
  backdropHex: string,
  saturation = CHROME_SATURATION,
): string {
  const { r, g, b } = hexToRgb(backdropHex);
  const s = saturation;
  // Filter Effects `saturate()` matrix, applied in sRGB like the browser's
  // CSS filter shorthand.
  const sr = (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b;
  const sg = (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b;
  const sb = (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b;
  const tint = hexToRgb(tintHex);
  const over = (t: number, back: number) =>
    Math.round(
      Math.min(255, Math.max(0, t * alpha + Math.min(255, Math.max(0, back)) * (1 - alpha))),
    );
  return rgbToHex(over(tint.r, sr), over(tint.g, sg), over(tint.b, sb));
}

/** Whether this webview implements View Transitions at all. */
function hasViewTransitions(): boolean {
  return typeof document !== "undefined" && typeof document.startViewTransition === "function";
}

const VIEW_TRANSITION_INPUT_EVENTS = ["pointermove", "pointerdown", "wheel"] as const;

/**
 * Ends a View Transition at the first pointer input that's hit-tested to
 * <html> rather than the live page. `pointer-events: none` on
 * ::view-transition (app.css) is meant to pass input through, but WebKit
 * ignores it and captures all input for the length of the transition, and
 * that hasn't been confirmed in WebView2 either — a 1.2s crossfade would otherwise
 * swallow hovers, clicks and wheel-scrolls on every track change under
 * Dynamic Artwork. Hit-testing is restored synchronously once skipped, so
 * the pointer movement that precedes a click lets that click land.
 */
function yieldViewTransitionToInput(transition: ViewTransition | undefined) {
  if (!transition) return;
  const root = document.documentElement;
  const onInput = (event: Event) => {
    if (event.target === root) transition.skipTransition();
  };
  for (const type of VIEW_TRANSITION_INPUT_EVENTS) {
    window.addEventListener(type, onInput, { capture: true, passive: true });
  }
  // A skipped transition (input above, or a newer theme change starting a
  // new one) rejects `ready` with an AbortError; that's expected, not an error.
  void transition.ready.catch(() => {});
  void transition.finished
    .catch(() => {})
    .finally(() => {
      for (const type of VIEW_TRANSITION_INPUT_EVENTS) {
        window.removeEventListener(type, onInput, { capture: true });
      }
    });
}

/**
 * Predefined static theme palettes. Each palette is curated to inherently satisfy:
 * 1. WCAG 2.1 SC 1.4.11 non-text contrast (>= 3:1) for color-accent against bg-main.
 * 2. At least 12% lightness delta separation between color-border and bg-main.
 * 3. WCAG AA text contrast (>= 4.5:1) for primary and secondary text.
 * 4. Legible on-accent text (>= 3:1) via pickAccessibleOnColor().
 * (ThemeStore.writeActiveTheme provides defense-in-depth runtime clamping for active themes).
 */
const RUBY_RED_COLORS: ThemeColors = {
  "bg-main": "#17110e",
  "bg-sidebar": "#6e0b1b",
  "bg-playerbar": "#17110e",
  "color-accent": "#c6162a",
  "color-accent-hover": "#f06090",
  "color-text-primary": "#ffffff",
  "color-text-secondary": "#e2e8f0",
  "color-border": "#974a5f",
};

const RUBY_RED_SEED = "#e11d48";
const NORDIC_BLUE_SEED = "#88c0d0";
const RETRO_AMBER_SEED = "#d97706";

const NORDIC_BLUE_COLORS: ThemeColors = {
  "bg-main": "#2e515f",
  "bg-sidebar": "#000910",
  "bg-playerbar": "#2e515f",
  "color-accent": "#45a7b9",
  "color-accent-hover": "#a3cfdc",
  "color-text-primary": "#ffffff",
  "color-text-secondary": "#e2e8f0",
  "color-border": "#55879a",
};

const METALLIC_COLORS: ThemeColors = {
  "bg-main": "#101d1d",
  "bg-sidebar": "#00020b",
  "bg-playerbar": "#101d1d",
  "color-accent": "#a18a47",
  "color-accent-hover": "#b7a267",
  "color-text-primary": "#ffffff",
  "color-text-secondary": "#e2e8f0",
  "color-border": "#af9350",
};

const SABRINA_COLORS: ThemeColors = {
  "bg-main": "#3E4B68",
  "bg-sidebar": "#280C00",
  "bg-playerbar": "#3D4A66",
  "color-accent": "#789de0",
  "color-accent-hover": "#E9B787",
  "color-text-primary": "#ffffff",
  "color-text-secondary": "#e2e8f0",
  "color-border": "#917053",
};

const TERMINAL_GREEN_COLORS: ThemeColors = {
  "bg-main": "#0f1f1d",
  "bg-sidebar": "#091514",
  "bg-playerbar": "#152a27",
  "color-accent": "#10b981",
  "color-accent-hover": "#34d399",
  "color-text-primary": "#f0fdfa",
  "color-text-secondary": "#99f6e4",
  "color-border": "#264842",
};

/**
 * color-text-secondary is darkened slightly from the source palette's
 * #5a6072 (L 0.118) to #565c6e (L 0.108) — the original fell just under
 * WCAG AA (4.37:1) against bg-main/bg-playerbar's #ddd6d4 (4.5:1 required);
 * this is the minimal HSL-lightness nudge needed to clear it.
 */
const DRIFTWOOD_COLORS: ThemeColors = {
  "bg-main": "#ddd6d4",
  "bg-sidebar": "#dfdfdf",
  "bg-playerbar": "#ddd6d4",
  "color-accent": "#765442",
  "color-accent-hover": "#62361e",
  "color-text-primary": "#16181d",
  "color-text-secondary": "#565c6e",
  "color-border": "#997766",
};

const FOXGLOVE_COLORS: ThemeColors = {
  "bg-main": "#4a3948",
  "bg-sidebar": "#602336",
  "bg-playerbar": "#4a3948",
  "color-accent": "#ba79a7",
  "color-accent-hover": "#b4b7db",
  "color-text-primary": "#ffffff",
  "color-text-secondary": "#e2e8f0",
  "color-border": "#853f4e",
};

export const PREDEFINED_THEMES: Theme[] = [
  {
    id: "dynamic-artwork",
    name: "Luminous",
    colors: {
      "bg-main": "var(--color-artwork-primary)",
      "bg-sidebar": "var(--color-artwork-sidebar)",
      "bg-playerbar": "var(--color-artwork-playerbar)",
      "color-accent": "var(--color-artwork-accent)",
      "color-accent-hover": "var(--color-artwork-accent-hover)",
      "color-text-primary": "#ffffff",
      "color-text-secondary": "#e2e8f0",
      "color-border": "var(--color-artwork-border)",
    },
  },
  {
    id: "system",
    name: "System",
    colors: { ...LUMINOUS_DARK_COLORS },
  },
  {
    id: "ruby-red",
    name: "Ruby Red",
    colors: { ...RUBY_RED_COLORS },
  },
  {
    id: "nordic-blue",
    name: "Nordic Blue",
    colors: { ...NORDIC_BLUE_COLORS },
  },
  {
    id: "retro-amber",
    name: "Retro Amber",
    colors: generatePaletteFromSeed(RETRO_AMBER_SEED),
  },
  {
    id: "metallic",
    name: "Metallic",
    colors: { ...METALLIC_COLORS },
  },
  {
    id: "sabrina",
    name: "Sabrina",
    colors: { ...SABRINA_COLORS },
  },
  {
    id: "terminal-green",
    name: "Terminal Green",
    colors: { ...TERMINAL_GREEN_COLORS },
  },
  {
    id: "driftwood",
    name: "Driftwood",
    colors: { ...DRIFTWOOD_COLORS },
  },
  {
    id: "foxglove",
    name: "Foxglove",
    colors: { ...FOXGLOVE_COLORS },
  },
];

const ARTWORK_TEXT_PRIMARY_DARK = "#ffffff";
const ARTWORK_TEXT_SECONDARY_DARK = "#e2e8f0";
const ARTWORK_TEXT_PRIMARY_LIGHT = "#16181d";
const ARTWORK_TEXT_SECONDARY_LIGHT = "#5a6072";

/**
 * Single source of truth for Dynamic Artwork's text color, conditioned on
 * the extracted cover art's isLight. Shared by resolvedColors (used to seed
 * "Save as Custom Theme") and applyActiveTheme (the live-rendered CSS
 * vars) so the two can't drift apart again (#156).
 */
function getArtworkTextColors(
  artColors: ExtractedColors,
): Pick<ThemeColors, "color-text-primary" | "color-text-secondary"> {
  return artColors.isLight
    ? {
        "color-text-primary": ARTWORK_TEXT_PRIMARY_LIGHT,
        "color-text-secondary": ARTWORK_TEXT_SECONDARY_LIGHT,
      }
    : {
        "color-text-primary": ARTWORK_TEXT_PRIMARY_DARK,
        "color-text-secondary": ARTWORK_TEXT_SECONDARY_DARK,
      };
}

type Rgb = { r: number; g: number; b: number };

/** Re-lightens/darkens an RGB color in HSL space, holding hue+saturation fixed. */
function withLightness(rgb: Rgb, l: number): Rgb {
  const hsl = rgbToHsl(rgb.r, rgb.g, rgb.b);
  return hslToRgb(hsl.h, hsl.s, Math.min(1, Math.max(0, l)));
}

function lightnessOf(rgb: Rgb): number {
  return rgbToHsl(rgb.r, rgb.g, rgb.b).l;
}

function clampLightness(rgb: Rgb, minL: number, maxL: number): Rgb {
  const hsl = rgbToHsl(rgb.r, rgb.g, rgb.b);
  if (hsl.l >= minL && hsl.l <= maxL) return rgb;
  return withLightness(rgb, Math.min(Math.max(hsl.l, minL), maxL));
}

/** Steps lightness down in HSL space until both fixed dark-theme text colors clear WCAG AA, or L bottoms out. */
function darkenUntilReadable(rgb: Rgb): Rgb {
  let candidate = rgb;
  let hsl = rgbToHsl(rgb.r, rgb.g, rgb.b);
  for (let i = 0; i < MAX_READABILITY_ADJUST_STEPS; i++) {
    const hex = rgbToHex(candidate.r, candidate.g, candidate.b);
    const primaryOk = checkWcagCompliance(ARTWORK_TEXT_PRIMARY_DARK, hex).wcagAA;
    const secondaryOk = checkWcagCompliance(ARTWORK_TEXT_SECONDARY_DARK, hex).wcagAA;
    if (primaryOk && secondaryOk) return candidate;
    if (hsl.l <= 0) return candidate;
    hsl = { ...hsl, l: Math.max(0, hsl.l - LIGHTNESS_STEP) };
    candidate = hslToRgb(hsl.h, hsl.s, hsl.l);
  }
  return candidate;
}

/** Steps lightness up in HSL space until both fixed light-theme text colors clear WCAG AA, or L tops out. */
function lightenUntilReadable(rgb: Rgb): Rgb {
  let candidate = rgb;
  let hsl = rgbToHsl(rgb.r, rgb.g, rgb.b);
  for (let i = 0; i < MAX_READABILITY_ADJUST_STEPS; i++) {
    const hex = rgbToHex(candidate.r, candidate.g, candidate.b);
    const primaryOk = checkWcagCompliance(ARTWORK_TEXT_PRIMARY_LIGHT, hex).wcagAA;
    const secondaryOk = checkWcagCompliance(ARTWORK_TEXT_SECONDARY_LIGHT, hex).wcagAA;
    if (primaryOk && secondaryOk) return candidate;
    if (hsl.l >= 1) return candidate;
    hsl = { ...hsl, l: Math.min(1, hsl.l + LIGHTNESS_STEP) };
    candidate = hslToRgb(hsl.h, hsl.s, hsl.l);
  }
  return candidate;
}

/**
 * WCAG AA contrast for normal-size text: what accent text keeps against bg-main.
 * Recorded as the contract of color.brand.accent-text in the design tokens
 * (dtcg.test.ts keeps the two equal); enforced here.
 */
export const ACCENT_TEXT_MIN_CONTRAST = 4.5;

/**
 * WCAG 2.1 SC 1.4.11 non-text contrast: what the accent keeps against bg-main,
 * for graphs, curves, nodes and sliders. Recorded as the contract of
 * color.brand.accent in the design tokens; enforced here.
 */
export const NON_TEXT_MIN_CONTRAST = 3;

/** Strongest accent tint any surface uses (`bg-brand-accent/20`); the clamp covers it and every lighter one. */
const ACCENT_TINT_ALPHA = 0.2;

/** The surfaces accent text is drawn on, as hex colours. */
export interface AccentTextSurfaces {
  main: string;
  sidebar: string;
  playerbar: string;
}

/**
 * Every background accent text can sit on: the three surfaces themselves and the
 * accent tint (chips, soft buttons, selected rows) composited over each.
 */
function accentTextBackgrounds(accent: string, surfaces: AccentTextSurfaces): string[] {
  const bases = [surfaces.main, surfaces.sidebar, surfaces.playerbar];
  return [...bases, ...bases.map((base) => mixHex(base, accent, ACCENT_TINT_ALPHA))];
}

function clampOnAll(color: string, backgrounds: string[]): string {
  let result = color;
  // Clamping against one background can undo another on mixed-polarity sets,
  // so settle over a couple of passes; same-polarity themes finish in one.
  for (let pass = 0; pass < 3; pass++) {
    const next = backgrounds.reduce(
      (c, bg) => clampForContrast(c, bg, ACCENT_TEXT_MIN_CONTRAST),
      result,
    );
    if (next === result) break;
    result = next;
  }
  return result;
}

/**
 * "Accent Text": the accent and its hover shade as they may appear on text and
 * icons, each clamped to at least 4.5:1 against every surface it is drawn on
 * (bg-main, bg-sidebar, bg-playerbar and the accent tints over them). The source
 * of every --color-accent-text / --color-accent-text-hover the store writes, so
 * the guarantee holds for any accent, including ones derived from cover art.
 */
export function accentTextColors(
  accent: string,
  accentHover: string,
  surfaces: AccentTextSurfaces,
): { accentText: string; accentTextHover: string } {
  const backgrounds = accentTextBackgrounds(accent, surfaces);
  return {
    accentText: clampOnAll(accent, backgrounds),
    accentTextHover: clampOnAll(accentHover, backgrounds),
  };
}

/** HSL lightness the sidebar and playerbar sit below the canvas (both cover polarities). */
const SIDEBAR_STEP = 0.06;
const PLAYERBAR_STEP = 0.02;

export function buildExtractedColors(colorCounts: ColorCount[]): ExtractedColors {
  const swatches = quantizeMedianCut(colorCounts, 24);
  const archetypes = extractArchetypes(swatches);
  const dominant = swatches.reduce(
    (max, s) => (s.population > max.population ? s : max),
    swatches[0],
  );

  // Derive all 6 Android Palette archetypes with fallbacks
  const vibrant = archetypes.vibrant || dominant;
  const lightVibrant = archetypes.lightVibrant || clampLightness(vibrant, 0.55, 0.85);
  const darkVibrant = archetypes.darkVibrant || clampLightness(vibrant, 0.15, 0.35);
  const muted = archetypes.muted || dominant;
  const lightMuted = archetypes.lightMuted || clampLightness(muted, 0.55, 0.85);
  const darkMuted = archetypes.darkMuted || clampLightness(muted, 0.15, 0.35);

  // Determine if cover art is light ($L > 0.40$)
  const dominantHsl = rgbToHsl(dominant.r, dominant.g, dominant.b);
  const isLight = dominantHsl.l > 0.4;

  // Map 6 archetypes to UI panel surfaces based on Light vs Dark Glass Mode
  let primaryRgb: Rgb;
  let sidebarRgb: Rgb;
  let playerbarRgb: Rgb;
  let accentRgb: Rgb;
  let accentHoverRgb: Rgb;
  let borderRgb: Rgb;

  // One-hue surfaces (#2051): the canvas, sidebar, playerbar and border all
  // keep the canvas colour's hue and saturation and differ only in lightness.
  // Only the accent pair may bring a second colour from the cover. The
  // readability loops step lightness only, so they preserve the hue.
  if (isLight) {
    primaryRgb = lightenUntilReadable(clampLightness(lightMuted, 0.7, 0.95));
    const l = lightnessOf(primaryRgb);
    sidebarRgb = lightenUntilReadable(withLightness(primaryRgb, l - SIDEBAR_STEP));
    playerbarRgb = lightenUntilReadable(withLightness(primaryRgb, l - PLAYERBAR_STEP));
    accentRgb = clampLightness(vibrant, 0.35, 0.65);
    accentHoverRgb = clampLightness(darkVibrant, 0.25, 0.55);
    borderRgb = withLightness(primaryRgb, lightnessOf(clampLightness(muted, 0.5, 0.8)));
  } else {
    primaryRgb = darkenUntilReadable(clampLightness(darkMuted, 0.0, 0.35));
    const l = lightnessOf(primaryRgb);
    sidebarRgb = darkenUntilReadable(withLightness(primaryRgb, l - SIDEBAR_STEP));
    playerbarRgb = darkenUntilReadable(withLightness(primaryRgb, l - PLAYERBAR_STEP));
    accentRgb = clampLightness(vibrant, 0.35, 0.75);
    accentHoverRgb = clampLightness(lightVibrant, 0.45, 0.85);
    borderRgb = withLightness(primaryRgb, lightnessOf(clampLightness(muted, 0.2, 0.5)));
  }

  const primaryHex = rgbToHex(primaryRgb.r, primaryRgb.g, primaryRgb.b);
  let accentHex = rgbToHex(accentRgb.r, accentRgb.g, accentRgb.b);

  // Guarantee WCAG 2.1 SC 1.4.11 non-text contrast (>= 3:1) for accent against canvas
  if (calculateContrastRatio(accentHex, primaryHex) < NON_TEXT_MIN_CONTRAST) {
    const altArchetype = isLight ? darkVibrant : lightVibrant;
    const altHex = rgbToHex(altArchetype.r, altArchetype.g, altArchetype.b);
    if (calculateContrastRatio(altHex, primaryHex) >= NON_TEXT_MIN_CONTRAST) {
      accentRgb = altArchetype;
      accentHex = altHex;
    } else {
      accentHex = clampForContrast(accentHex, primaryHex, NON_TEXT_MIN_CONTRAST);
      accentRgb = hexToRgb(accentHex);
    }
  }

  // Ensure accent hover maintains non-text contrast and interactive distinction
  let accentHoverHex = rgbToHex(accentHoverRgb.r, accentHoverRgb.g, accentHoverRgb.b);
  if (calculateContrastRatio(accentHoverHex, primaryHex) < NON_TEXT_MIN_CONTRAST) {
    accentHoverHex = clampForContrast(accentHoverHex, primaryHex, NON_TEXT_MIN_CONTRAST);
    accentHoverRgb = hexToRgb(accentHoverHex);
  }
  if (accentHoverHex === accentHex) {
    accentHoverHex = ensureLightnessSeparation(accentHoverHex, accentHex, 0.08);
    accentHoverRgb = hexToRgb(accentHoverHex);
  }

  // Ensure border maintains at least 12% lightness separation from canvas
  let borderHex = rgbToHex(borderRgb.r, borderRgb.g, borderRgb.b);
  borderHex = ensureLightnessSeparation(borderHex, primaryHex, 0.12);
  borderRgb = hexToRgb(borderHex);

  return {
    vibrant: rgbToHex(vibrant.r, vibrant.g, vibrant.b),
    lightVibrant: rgbToHex(lightVibrant.r, lightVibrant.g, lightVibrant.b),
    darkVibrant: rgbToHex(darkVibrant.r, darkVibrant.g, darkVibrant.b),
    muted: rgbToHex(muted.r, muted.g, muted.b),
    lightMuted: rgbToHex(lightMuted.r, lightMuted.g, lightMuted.b),
    darkMuted: rgbToHex(darkMuted.r, darkMuted.g, darkMuted.b),
    isLight,
    primary: rgbToHex(primaryRgb.r, primaryRgb.g, primaryRgb.b),
    sidebar: rgbToHex(sidebarRgb.r, sidebarRgb.g, sidebarRgb.b),
    playerbar: rgbToHex(playerbarRgb.r, playerbarRgb.g, playerbarRgb.b),
    accent: rgbToHex(accentRgb.r, accentRgb.g, accentRgb.b),
    accentHover: rgbToHex(accentHoverRgb.r, accentHoverRgb.g, accentHoverRgb.b),
    border: rgbToHex(borderRgb.r, borderRgb.g, borderRgb.b),
  };
}

export async function extractColorsFromImage(imgUrl: string): Promise<ExtractedColors> {
  return (await readImageColors(imgUrl)) ?? getFallbackColors();
}

/** The image's own colors, or null when it can't be loaded or read. */
function readImageColors(imgUrl: string): Promise<ExtractedColors | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve(null);
          return;
        }

        canvas.width = 40;
        canvas.height = 40;
        ctx.drawImage(img, 0, 0, 40, 40);

        const imgData = ctx.getImageData(0, 0, 40, 40);
        const data = imgData.data;

        const colorBuckets = new Map<string, number>();
        // Composite semi/fully transparent pixels (e.g. PNG radio station logos)
        // over a dark neutral backdrop so white/colored logos don't lose their
        // background or flip the entire UI light.
        const BACKDROP_R = 30;
        const BACKDROP_G = 34;
        const BACKDROP_B = 42;

        for (let i = 0; i < data.length; i += 4) {
          const alpha = data[i + 3] / 255;
          const r = Math.round(data[i] * alpha + BACKDROP_R * (1 - alpha));
          const g = Math.round(data[i + 1] * alpha + BACKDROP_G * (1 - alpha));
          const b = Math.round(data[i + 2] * alpha + BACKDROP_B * (1 - alpha));

          // Pre-quantize to a 16-step RGB grid so Median Cut works over a
          // manageable candidate pool instead of up to 1600 raw pixels.
          const qr = Math.floor(r / 16) * 16;
          const qg = Math.floor(g / 16) * 16;
          const qb = Math.floor(b / 16) * 16;
          const key = `${qr},${qg},${qb}`;

          colorBuckets.set(key, (colorBuckets.get(key) || 0) + 1);
        }

        if (colorBuckets.size === 0) {
          resolve(null);
          return;
        }

        const colorCounts: ColorCount[] = Array.from(colorBuckets.entries()).map(
          ([key, bucketCount]) => {
            const [r, g, b] = key.split(",").map(Number);
            return { r, g, b, count: bucketCount };
          },
        );

        resolve(buildExtractedColors(colorCounts));
      } catch (e) {
        console.error("Failed to process image colors:", e);
        resolve(null);
      }
    };

    img.onerror = () => {
      resolve(null);
    };

    img.src = imgUrl;
  });
}

function getFallbackColors(): ExtractedColors {
  return {
    vibrant: "#88c0d0",
    lightVibrant: "#8fbcbb",
    darkVibrant: "#5e81ac",
    muted: "#4c566a",
    lightMuted: "#d8dee9",
    darkMuted: "#2e3440",
    isLight: false,
    primary: "#2e3440",
    sidebar: "#242933",
    playerbar: "#2b303c",
    accent: "#88c0d0",
    accentHover: "#8fbcbb",
    border: "#3b4252",
  };
}

export class ThemeStore {
  activeThemeId = $state<string>("system");
  customThemes = $state<Theme[]>([]);
  artworkColors = $state<ExtractedColors | null>(null);
  isExtractingArtworkColors = $state<boolean>(false);
  systemColorScheme = $state<"light" | "dark">("dark");
  /**
   * Sub-setting of the System theme (#692): "system" keeps following the OS
   * preference (default), while "light"/"dark" pin the System theme's
   * resolved scheme regardless of what the OS reports. Distinct from
   * systemColorScheme, which always tracks the raw OS preference so it's
   * still available to resolve against once the user switches back to
   * "system".
   */
  colorSchemeMode = $state<"light" | "dark" | "system">("system");

  /**
   * Add-on theme id restored from settings (or the last one active) that
   * isn't usable right now — unregistered, unowned or still downloading.
   * The saved `active_theme_id` is never overwritten while this is set, so
   * the choice comes back once the add-on becomes owned again.
   */
  pendingAddonThemeId: string | null = null;
  /**
   * Active palette-adaptive add-on id (`adaptToTheme: true`), layered on top
   * of whatever colour theme (`activeThemeId`) the user has selected.
   */
  activeOverlayAddonId = $state<string | null>(null);
  pendingOverlayAddonId: string | null = null;
  /** True while the painted theme is a pending add-on's provisional palette (#1438). */
  private paintedProvisional = false;
  private addons: AddonsStore;
  private unsubscribeAddons: (() => void) | null = null;
  private events = createEventScope(import.meta.hot);
  private listenerRegistered = false;

  constructor(addons: AddonsStore = addonsStore) {
    this.addons = addons;
  }

  async init() {
    this.watchSystemColorScheme();
    this.unsubscribeAddons ??= this.addons.subscribe(() => this.reconcileAddonTheme());

    await this.loadThemeSettings();
    await this.queryGpuCompositing();
    this.applyActiveTheme();

    if (!this.listenerRegistered) {
      this.listenerRegistered = true;
      try {
        await this.events.listen("themes-changed", () => {
          void this.reloadFromBackend();
        });
      } catch {
        // Event listener unavailable in non-Tauri test environments
      }
    }
  }

  private async reloadFromBackend() {
    await this.loadThemeSettings();
    this.applyActiveTheme();
  }

  private async loadThemeSettings() {
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      if (settings) {
        if (settings.custom_themes !== undefined) {
          try {
            this.customThemes = settings.custom_themes ? JSON.parse(settings.custom_themes) : [];
          } catch (e) {
            console.error("Failed to parse custom_themes:", e);
          }
        }
        if (settings.active_theme_id) {
          const themeId = settings.active_theme_id;
          if (this.isBuiltInThemeId(themeId)) {
            this.pendingAddonThemeId = null;
            this.activeThemeId = themeId;
          } else {
            // Not a predefined or custom theme: assume an add-on id and wait
            // for the registry to report it owned (reconcileAddonTheme).
            this.pendingAddonThemeId = themeId;
          }
        }
        if (settings.active_overlay_addon_id !== undefined) {
          const overlayId = settings.active_overlay_addon_id;
          if (!overlayId) {
            this.pendingOverlayAddonId = null;
            this.activeOverlayAddonId = null;
          } else if (this.addons.isUsable(overlayId)) {
            this.pendingOverlayAddonId = null;
            this.activeOverlayAddonId = overlayId;
          } else {
            this.pendingOverlayAddonId = overlayId;
          }
        }
        if (
          settings.color_scheme_mode === "light" ||
          settings.color_scheme_mode === "dark" ||
          settings.color_scheme_mode === "system"
        ) {
          this.colorSchemeMode = settings.color_scheme_mode;
        }
      }
    } catch (e) {
      console.error("Failed to init ThemeStore:", e);
    }
  }

  /**
   * Reads the OS light/dark preference and listens for changes so the
   * "Luminous" auto-theme (and its logo gradient, computed in JS from a
   * literal hex accent) can react live without a page reload.
   */
  watchSystemColorScheme() {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    this.systemColorScheme = mq.matches ? "dark" : "light";
    mq.addEventListener("change", (e) => {
      this.systemColorScheme = e.matches ? "dark" : "light";
      if (this.activeThemeId === "system" && this.colorSchemeMode === "system") {
        this.applyActiveTheme();
      }
    });
  }

  /**
   * The System theme's actual resolved scheme: the OS preference when
   * colorSchemeMode is "system", or the pinned mode otherwise.
   */
  get effectiveColorScheme(): "light" | "dark" {
    return this.colorSchemeMode === "system" ? this.systemColorScheme : this.colorSchemeMode;
  }

  /** Pins or unpins the System theme's Light/Dark resolution (#692). */
  async setColorSchemeMode(mode: "light" | "dark" | "system") {
    this.colorSchemeMode = mode;
    if (this.activeThemeId === "system") {
      this.applyActiveTheme();
    }
    await invoke("set_app_setting", { key: "color_scheme_mode", value: mode });
  }

  get isGlassTheme(): boolean {
    // Every theme gets the glass treatment now — chrome panels always
    // render translucent/blurred, computed from whichever theme is active.
    return true;
  }

  /**
   * A saved add-on theme the backend hasn't ruled on yet. Its public palette
   * (no overlay) stands in so the app isn't painted as System for a moment on
   * every launch (#1438). Never overrides a theme picked since launch, and
   * ends as soon as the backend reports the add-on unowned, unavailable or
   * failed.
   */
  private get provisionalAddonTheme(): Theme | null {
    const id = this.pendingAddonThemeId;
    if (!id || this.activeThemeId !== "system") return null;
    const entry = ADDON_CATALOG.find((e) => e.id === id);
    if (!entry) return null;
    const state = this.addons.statuses[id]?.state;
    const undecided =
      state === undefined || state === "purchasing" || state === "downloading" || state === "owned";
    return undecided ? { id: entry.id, name: entry.name, colors: entry.colors } : null;
  }

  get currentTheme(): Theme {
    const provisional = this.provisionalAddonTheme;
    if (provisional) return provisional;
    const predefined = PREDEFINED_THEMES.find((t) => t.id === this.activeThemeId);
    if (predefined) return predefined;
    const custom = this.customThemes.find((t) => t.id === this.activeThemeId);
    if (custom) return custom;
    const addon = this.addons.isUsable(this.activeThemeId)
      ? this.addons.asTheme(this.activeThemeId)
      : undefined;
    return addon || PREDEFINED_THEMES.find((t) => t.id === "system") || PREDEFINED_THEMES[0];
  }

  /** The active add-on theme when one is selected and usable, else null. */
  get activeAddon(): AddonTheme | null {
    if (this.addons.isUsable(this.activeThemeId)) {
      return this.addons.themes[this.activeThemeId];
    }
    if (this.activeOverlayAddonId && this.addons.isUsable(this.activeOverlayAddonId)) {
      return this.addons.themes[this.activeOverlayAddonId];
    }
    return null;
  }

  /**
   * Inline CSS style for a layout area's repeating pattern/texture when the
   * active add-on declares `areaBackgrounds[area]`, or `null` when none applies.
   * Uses CSS `mask-image` + `background-color` so monochrome/alpha pattern
   * assets tint automatically to the active theme's resolved palette.
   */
  areaBackgroundStyle(area: AppArea): string | null {
    const addon = this.activeAddon;
    const spec = addon?.areaBackgrounds?.[area];
    if (!addon || !spec?.pattern) return null;

    const colors = this.resolvedColors;
    const tintColor =
      spec.tint === "accent-hover"
        ? colors["color-accent-hover"]
        : spec.tint === "border"
          ? colors["color-border"]
          : spec.tint === "text-primary"
            ? colors["color-text-primary"]
            : spec.tint === "text-secondary"
              ? colors["color-text-secondary"]
              : colors["color-accent"];
    const opacity =
      typeof spec.opacity === "number" && Number.isFinite(spec.opacity)
        ? Math.min(1, Math.max(0, spec.opacity))
        : 0.16;
    const size = spec.size || "64px 64px";
    const repeat = spec.repeat || "repeat";
    const position = spec.position || "0 0";
    const url = addonFrameUrl(addon.id, spec.pattern);

    return [
      `background-color: ${tintColor}`,
      `opacity: ${opacity}`,
      `-webkit-mask-image: url("${url}")`,
      `mask-image: url("${url}")`,
      `-webkit-mask-size: ${size}`,
      `mask-size: ${size}`,
      `-webkit-mask-repeat: ${repeat}`,
      `mask-repeat: ${repeat}`,
      `-webkit-mask-position: ${position}`,
      `mask-position: ${position}`,
    ].join("; ");
  }

  private isBuiltInThemeId(themeId: string): boolean {
    return (
      PREDEFINED_THEMES.some((t) => t.id === themeId) ||
      this.customThemes.some((t) => t.id === themeId)
    );
  }

  /**
   * Keeps the active theme honest as add-on ownership changes: re-applies a
   * pending add-on theme once it is owned, and falls back to System (in
   * memory only — the saved choice stays) when the active one stops being
   * usable, e.g. a refund or a revoked key.
   */
  reconcileAddonTheme() {
    if (this.pendingOverlayAddonId && this.addons.isUsable(this.pendingOverlayAddonId)) {
      this.activeOverlayAddonId = this.pendingOverlayAddonId;
      this.pendingOverlayAddonId = null;
    } else if (this.activeOverlayAddonId && !this.addons.isUsable(this.activeOverlayAddonId)) {
      this.pendingOverlayAddonId = this.activeOverlayAddonId;
      this.activeOverlayAddonId = null;
    }

    const pending = this.pendingAddonThemeId;
    if (pending && this.addons.isUsable(pending)) {
      this.pendingAddonThemeId = null;
      this.activeThemeId = pending;
      this.applyActiveTheme();
      return;
    }
    const active = this.activeThemeId;
    if (!this.isBuiltInThemeId(active) && !this.addons.isUsable(active)) {
      this.pendingAddonThemeId = active;
      this.activeThemeId = "system";
      this.applyActiveTheme();
      return;
    }
    // The provisional palette ends when the backend rules the add-on unowned,
    // unavailable or failed; repaint only then, as each repaint crossfades.
    if (this.paintedProvisional && this.provisionalAddonTheme === null) this.applyActiveTheme();
  }

  /**
   * The active theme's actual literal hex colors — resolves System's
   * scheme-dependent palette and Dynamic Artwork's `var(--color-artwork-*)`
   * references to real values. Use this (not currentTheme.colors, and
   * never getComputedStyle of the live CSS custom properties) whenever a
   * UI component needs the theme's true colors: reading the live CSS vars
   * is unreliable while Design Tools' live-preview is active, since that
   * preview temporarily overwrites those same custom properties with
   * whatever's being edited.
   */
  get resolvedColors(): ThemeColors {
    const theme = this.currentTheme;
    if (theme.id === "system") {
      return this.effectiveColorScheme === "dark" ? LUMINOUS_DARK_COLORS : LUMINOUS_LIGHT_COLORS;
    }
    if (theme.id === "dynamic-artwork") return this.artworkThemeColors;
    const colors = completeColors(theme.colors);
    return theme.isCustom ? withReadableText(colors) : colors;
  }

  /**
   * Dynamic Artwork's literal colors, taken from the playing cover (or the
   * fallback palette) whether or not that theme is the active one.
   */
  get artworkThemeColors(): ThemeColors {
    const theme = PREDEFINED_THEMES.find((t) => t.id === "dynamic-artwork")!;
    const artColors = this.artworkColors || getFallbackColors();
    return {
      ...theme.colors,
      "bg-main": artColors.primary,
      "bg-sidebar": artColors.sidebar,
      "bg-playerbar": artColors.playerbar,
      "color-accent": artColors.accent,
      "color-accent-hover": artColors.accentHover,
      "color-border": artColors.border,
      ...getArtworkTextColors(artColors),
    };
  }

  async setTheme(themeId: string) {
    if (this.isBuiltInThemeId(themeId) || this.addons.isUsable(themeId)) {
      this.pendingAddonThemeId = null;
      this.activeThemeId = themeId;
      // Fixed (non-adaptive) add-on themes own the overlay slot, so clear any
      // active adaptive overlay add-on when switching to one.
      if (!this.isBuiltInThemeId(themeId) && !this.addons.themes[themeId]?.adaptToTheme) {
        this.pendingOverlayAddonId = null;
        this.activeOverlayAddonId = null;
        void invoke("set_app_setting", { key: "active_overlay_addon_id", value: "" });
      }
      this.applyActiveTheme();
      await invoke("set_app_setting", { key: "active_theme_id", value: themeId });
    }
  }

  /**
   * Activates or clears a palette-adaptive add-on (`adaptToTheme: true`)
   * without changing the user's selected colour theme (`activeThemeId`),
   * unless `activeThemeId` is currently a fixed add-on theme (e.g. Mothman),
   * in which case it falls back to `"system"` so the adaptive overlay can take
   * over.
   */
  async setOverlayAddon(addonId: string | null) {
    if (addonId === null || this.addons.isUsable(addonId)) {
      if (addonId !== null && !this.isBuiltInThemeId(this.activeThemeId)) {
        this.pendingAddonThemeId = null;
        this.activeThemeId = "system";
        this.applyActiveTheme();
        await invoke("set_app_setting", { key: "active_theme_id", value: "system" });
      }
      this.pendingOverlayAddonId = null;
      this.activeOverlayAddonId = addonId;
      await invoke("set_app_setting", {
        key: "active_overlay_addon_id",
        value: addonId ?? "",
      });
    }
  }

  async addCustomTheme(theme: Theme) {
    const existingIndex = this.customThemes.findIndex((t) => t.id === theme.id);
    if (existingIndex >= 0) {
      this.customThemes[existingIndex] = theme;
    } else {
      this.customThemes.push(theme);
    }
    this.pendingAddonThemeId = null;
    this.activeThemeId = theme.id;
    this.applyActiveTheme();

    await invoke("set_app_setting", {
      key: "custom_themes",
      value: JSON.stringify(this.customThemes),
    });
    await invoke("set_app_setting", { key: "active_theme_id", value: theme.id });
  }

  async deleteCustomTheme(themeId: string) {
    this.customThemes = this.customThemes.filter((t) => t.id !== themeId);
    await invoke("set_app_setting", {
      key: "custom_themes",
      value: JSON.stringify(this.customThemes),
    });

    if (this.activeThemeId === themeId) {
      await this.setTheme("system");
    }
  }

  async importTheme(filePath: string): Promise<Theme> {
    const imported = await invoke<Theme>("import_theme", { filePath });
    const requiredColors: (keyof ThemeColors)[] = [
      "bg-main",
      "bg-sidebar",
      "bg-playerbar",
      "color-accent",
      "color-accent-hover",
      "color-text-primary",
      "color-text-secondary",
      "color-border",
    ];
    for (const key of requiredColors) {
      if (
        !imported.colors ||
        typeof imported.colors[key] !== "string" ||
        !imported.colors[key].trim()
      ) {
        throw new Error(`Missing or invalid color: ${key}`);
      }
    }
    imported.isCustom = true;
    await this.addCustomTheme(imported);
    return imported;
  }

  async exportTheme(theme: Theme, exportPath: string): Promise<void> {
    await invoke("export_theme", { theme, exportPath });
  }

  async updateArtworkColors(song: Song | undefined) {
    if (!song) {
      this.resetArtworkColors();
      return;
    }

    this.isExtractingArtworkColors = true;
    try {
      let url: string | null = null;
      if (song.art_manual) {
        url = resolveArtUrl(song.art_manual);
      } else if (song.art_automatic) {
        url = resolveArtUrl(song.art_automatic);
      } else if (song.art_embedded) {
        try {
          const uri = await invoke<string | null>("get_cover_art_uri", { songId: song.id });
          if (uri) {
            url = getCoverArtUrl(uri);
          }
        } catch (e) {
          console.error("Failed to query cover art URI in themeStore:", e);
        }
      }

      if (!url) {
        this.resetArtworkColors();
        return;
      }

      try {
        const colors = await readImageColors(url);
        if (colors) this.applyArtworkColors(colors);
        else this.resetArtworkColors();
      } catch (e) {
        console.error("Failed to extract artwork colors:", e);
        this.resetArtworkColors();
      }
    } finally {
      this.isExtractingArtworkColors = false;
    }
  }

  applyArtworkColors(colors: ExtractedColors, skipApplyActiveTheme = false) {
    this.artworkColors = colors;
    if (typeof document === "undefined") return;
    this.writeArtworkVars(colors, skipApplyActiveTheme);
  }

  resetArtworkColors(skipApplyActiveTheme = false) {
    this.artworkColors = null;
    if (typeof document === "undefined") return;
    this.writeArtworkVars(
      {
        primary: "#2e3440",
        sidebar: "#242933",
        playerbar: "#2b303c",
        accent: "#88c0d0",
        accentHover: "#8fbcbb",
        border: "#3b4252",
      },
      skipApplyActiveTheme,
    );
  }

  /**
   * Writes the --color-artwork-* vars. While Dynamic Artwork is active they
   * feed --bg-main etc. directly, so they're written inside the same theme
   * commit as the rest of the theme (see commitThemeChange()) — written
   * before it, they'd already show in the crossfade's "old" snapshot.
   */
  private writeArtworkVars(
    colors: Omit<ExtractedColors, "isLight">,
    skipApplyActiveTheme: boolean,
  ) {
    const write = () => {
      const root = document.documentElement;
      root.style.setProperty("--color-artwork-primary", colors.primary);
      root.style.setProperty("--color-artwork-sidebar", colors.sidebar);
      root.style.setProperty("--color-artwork-playerbar", colors.playerbar);
      root.style.setProperty("--color-artwork-accent", colors.accent);
      root.style.setProperty("--color-artwork-accent-hover", colors.accentHover);
      root.style.setProperty("--color-artwork-border", colors.border);
    };

    if (!skipApplyActiveTheme && this.activeThemeId === "dynamic-artwork") {
      this.commitThemeChange(() => {
        write();
        this.applyActiveTheme(true);
      });
    } else {
      write();
    }
  }

  applyThemeColorsPreview(colors: ThemeColors) {
    if (typeof document === "undefined") return;

    const resolvedAccent = colors["color-accent"];
    const resolvedAccentHover = colors["color-accent-hover"];
    const resolvedBgMain = colors["bg-main"];
    const resolvedBgSidebar = colors["bg-sidebar"];
    const resolvedBgPlayerbar = colors["bg-playerbar"];

    const accentContrastText = pickAccessibleOnColor(resolvedAccent);
    const { accentText, accentTextHover } = accentTextColors(resolvedAccent, resolvedAccentHover, {
      main: resolvedBgMain,
      sidebar: resolvedBgSidebar,
      playerbar: resolvedBgPlayerbar,
    });

    let styleEl = document.getElementById("luminous-theme-style");
    if (!styleEl) {
      styleEl = document.createElement("style");
      styleEl.id = "luminous-theme-style";
      document.head.appendChild(styleEl);
    }

    styleEl.innerHTML = `
      :root {
        --bg-main: ${colors["bg-main"]};
        --bg-sidebar: ${colors["bg-sidebar"]};
        --bg-playerbar: ${colors["bg-playerbar"]};
        --color-accent: ${colors["color-accent"]};
        --color-accent-hover: ${colors["color-accent-hover"]};
        --color-text-primary: ${colors["color-text-primary"]};
        --color-text-secondary: ${colors["color-text-secondary"]};
        --color-border: ${colors["color-border"]};
        --color-accent-contrast: ${accentContrastText};
        --color-accent-text: ${accentText};
        --color-accent-text-hover: ${accentTextHover};
      }
    `;

    this.applyGlassVars(resolvedBgMain, resolvedBgSidebar, resolvedBgPlayerbar);
  }

  /**
   * Glass rendering vars — computed for every theme (not just System) so
   * all four chrome panels get the blur/tint/shine treatment regardless
   * of which theme is active. isDark comes from this theme's own bg-main
   * luminance rather than systemColorScheme, since only System tracks the
   * OS scheme — every other theme has fixed colors. Rendering-only,
   * separate from the opaque theme colors — alpha never reaches a color
   * picker, see hexToRgbaString(). All arguments must be literal hex.
   */
  private applyGlassVars(bgMain: string, bgSidebar: string, bgPlayerbar: string) {
    const root = document.documentElement;
    root.classList.toggle("theme-glass", true);

    const isDark = !isLightColor(bgMain);
    // Lets the OS-drawn date-picker popup match the theme (see app.css).
    root.style.setProperty("--picker-color-scheme", isDark ? "dark" : "light");
    const alpha = glassAlpha(isDark);
    root.style.setProperty("--glass-bg-sidebar", hexToRgbaString(bgSidebar, alpha));
    root.style.setProperty("--glass-bg-playerbar", hexToRgbaString(bgPlayerbar, alpha));
    root.style.setProperty("--glass-solid-sidebar", flatGlassColor(bgSidebar, alpha, bgMain));
    root.style.setProperty("--acrylic-chrome-opacity", `${alpha * 100}%`);
    root.style.setProperty(
      "--glass-border-color",
      isDark ? "rgba(255, 255, 255, 0.10)" : "rgba(15, 15, 20, 0.08)",
    );

    const elevation = isDark
      ? "0 8px 32px rgba(0, 0, 0, 0.45)"
      : "0 8px 32px rgba(15, 15, 20, 0.10)";
    const highlight = isDark
      ? "inset 0 1px 0 rgba(255, 255, 255, 0.14)"
      : "inset 0 1px 0 rgba(255, 255, 255, 0.9)";
    // The top nav paints the two halves separately (its own compositor layer
    // for the elevation), so they are the source of truth; --glass-shadow
    // composes them for every other panel.
    root.style.setProperty("--glass-elevation", elevation);
    root.style.setProperty("--glass-highlight", highlight);
    root.style.setProperty("--glass-shadow", "var(--glass-elevation), var(--glass-highlight)");
  }

  /** Set while a theme change is being written, so nested applies join it. */
  private committingTheme = false;
  private hasAppliedTheme = false;

  /**
   * Whether the webview renders with GPU compositing (see
   * webview_gpu_compositing in commands/window.rs) — false only when the user
   * has disabled WebKitGTK's GPU rendering by env var. `null` until
   * init() hears back. Chrome styling treats only an explicit `false` as
   * "no GPU" (opaque panels instead of backdrop-filter, a fade instead of
   * the 3D flip), so Linux and Windows otherwise look the same. View
   * Transitions need an explicit `true`: WebKitGTK exposes
   * startViewTransition() either way but segfaults on the first one without
   * GPU rendering, so an unanswered or failed query must fall back to the
   * @property morph, never to a crash.
   */
  gpuCompositing = $state<boolean | null>(null);

  private async queryGpuCompositing() {
    try {
      this.gpuCompositing = (await invoke<boolean>("webview_gpu_compositing")) === true;
      // Lets the player bar and miniplayer drop their backdrop-filter.
      document.documentElement.classList.toggle("no-gpu-compositing", !this.gpuCompositing);
    } catch (e) {
      console.error("Failed to query webview GPU compositing:", e);
    }
  }

  private supportsViewTransitions(): boolean {
    return this.gpuCompositing === true && hasViewTransitions();
  }

  /**
   * Writes a theme change to the DOM — as a View Transition crossfade when
   * the webview supports one. A crossfade snapshots the old frame once and
   * fades it into the live new one on the compositor; the fallback
   * @property morph in app.css instead restyles and repaints the entire
   * document (every glass panel included) on every frame of the
   * transition, which staggers on laptop GPUs. The first application at
   * startup and nested applies (applyArtworkColors → applyActiveTheme) are
   * written directly. A newer change arriving mid-crossfade skips the
   * running one, but its DOM writes still run — nothing is lost.
   */
  private commitThemeChange(write: () => void) {
    const run = () => {
      this.committingTheme = true;
      try {
        write();
      } finally {
        this.committingTheme = false;
      }
    };

    const animate =
      this.hasAppliedTheme &&
      !this.committingTheme &&
      this.supportsViewTransitions() &&
      !prefersReducedMotion();
    // First paint and reduced motion apply at once, with or without View
    // Transitions; only a later, user-visible change may morph.
    const instant = !this.hasAppliedTheme || prefersReducedMotion();
    this.hasAppliedTheme = true;
    if (this.supportsViewTransitions()) {
      // Turns off the @property morph (see app.css) — the crossfade
      // replaces it, and under reduced motion changes apply instantly.
      document.documentElement.classList.add("theme-vt");
    }
    if (animate) {
      yieldViewTransitionToInput(document.startViewTransition(run));
    } else if (instant) {
      // Where View Transitions are off (and always on the first apply, before
      // the backend has said whether they're available) the @property morph
      // would otherwise fade the first paint in from the design tokens' dark
      // colours, and ignore reduced motion, over --theme-morph-duration.
      const root = document.documentElement;
      root.classList.add("theme-instant");
      run();
      // Commit the new values while transitions are off, or removing the
      // class in the same frame would start the morph anyway.
      void getComputedStyle(root).getPropertyValue("--bg-main");
      root.classList.remove("theme-instant");
    } else {
      run();
    }
  }

  applyActiveTheme(skipApplyArtworkColors = false) {
    if (typeof document === "undefined") return;
    this.commitThemeChange(() => this.writeActiveTheme(skipApplyArtworkColors));
  }

  private writeActiveTheme(skipApplyArtworkColors: boolean) {
    const theme = this.currentTheme;
    this.paintedProvisional = this.provisionalAddonTheme !== null;

    // updateArtworkColors() only re-extracts/applies colors on a song
    // change (see player.svelte.ts), so switching *to* Dynamic Artwork
    // while a song is already playing would otherwise leave the
    // --color-artwork-* CSS vars stale (or unset) until the next track —
    // sync them from whatever's already cached (or the fallback palette)
    // right away instead of waiting for that next update.
    if (!skipApplyArtworkColors && theme.id === "dynamic-artwork") {
      this.applyArtworkColors(this.artworkColors || getFallbackColors(), true);
    }

    const isLuminous = theme.id === "system";
    // The System theme's live colors come from whichever scheme is
    // effectively active (OS preference, or a pinned Light/Dark mode), not
    // the static preview colors on the theme entry.
    const colors = isLuminous
      ? this.effectiveColorScheme === "dark"
        ? LUMINOUS_DARK_COLORS
        : LUMINOUS_LIGHT_COLORS
      : theme.isCustom
        ? withReadableText(completeColors(theme.colors))
        : completeColors(theme.colors);

    // Heuristically derived, not hand-picked: text rendered directly on
    // the accent color (active nav items, filled buttons) needs contrast
    // against whatever that accent happens to be — including a
    // user-chosen custom-theme accent — not just the canvas-tuned
    // text-primary/secondary. Computed for every theme, always kept in
    // sync with the active accent. Dynamic Artwork's `color-accent` is a
    // CSS var reference (not a literal hex), so resolve it to the real
    // extracted color first.
    const resolvedAccent =
      theme.id === "dynamic-artwork"
        ? (this.artworkColors || getFallbackColors()).accent
        : colors["color-accent"];

    // "Accent Text" — the only accent-derived color allowed on text/icons
    // (everything else must be Primary or Secondary text). Unlike
    // resolvedAccent (used for solid-fill surfaces, where accentContrastText
    // above supplies the on-top text color), this is the accent itself
    // clamped to WCAG AA 4.5:1 against bg-main, since raw accent-as-text has
    // no such guarantee for custom or Dynamic Artwork themes, and even
    // hand-picked theme accents are only checked against bg-main directly —
    // not the translucent accent-tinted surfaces (badges, hover states) text
    // often actually renders on. Both bg-main and accent-hover need the same
    // dynamic-artwork CSS-var-reference resolution as resolvedAccent above.
    const resolvedBgMain =
      theme.id === "dynamic-artwork"
        ? (this.artworkColors || getFallbackColors()).primary
        : colors["bg-main"];
    const resolvedBgSidebar =
      theme.id === "dynamic-artwork"
        ? (this.artworkColors || getFallbackColors()).sidebar
        : colors["bg-sidebar"];
    const resolvedBgPlayerbar =
      theme.id === "dynamic-artwork"
        ? (this.artworkColors || getFallbackColors()).playerbar
        : colors["bg-playerbar"];
    const resolvedAccentHover =
      theme.id === "dynamic-artwork"
        ? (this.artworkColors || getFallbackColors()).accentHover
        : colors["color-accent-hover"];
    const resolvedBorder =
      theme.id === "dynamic-artwork"
        ? (this.artworkColors || getFallbackColors()).border
        : colors["color-border"];

    // Non-text UI components (graphs, curves, nodes, sliders) require >= 3:1 contrast against bg-main (WCAG 2.1 SC 1.4.11).
    const safeAccent = clampForContrast(resolvedAccent, resolvedBgMain, NON_TEXT_MIN_CONTRAST);
    const safeBorder = ensureLightnessSeparation(resolvedBorder, resolvedBgMain, 0.12);

    const accentContrastText = pickAccessibleOnColor(safeAccent);
    const { accentText, accentTextHover } = accentTextColors(resolvedAccent, resolvedAccentHover, {
      main: resolvedBgMain,
      sidebar: resolvedBgSidebar,
      playerbar: resolvedBgPlayerbar,
    });

    const artworkTextColors =
      theme.id === "dynamic-artwork"
        ? getArtworkTextColors(this.artworkColors || getFallbackColors())
        : null;
    const textPrimary = artworkTextColors
      ? artworkTextColors["color-text-primary"]
      : colors["color-text-primary"];
    const textSecondary = artworkTextColors
      ? artworkTextColors["color-text-secondary"]
      : colors["color-text-secondary"];

    let styleEl = document.getElementById("luminous-theme-style");
    if (!styleEl) {
      styleEl = document.createElement("style");
      styleEl.id = "luminous-theme-style";
      document.head.appendChild(styleEl);
    }

    styleEl.innerHTML = `
      :root {
        --bg-main: ${colors["bg-main"]};
        --bg-sidebar: ${colors["bg-sidebar"]};
        --bg-playerbar: ${colors["bg-playerbar"]};
        --color-accent: ${theme.id === "dynamic-artwork" ? colors["color-accent"] : safeAccent};
        --color-accent-hover: ${colors["color-accent-hover"]};
        --color-text-primary: ${textPrimary};
        --color-text-secondary: ${textSecondary};
        --color-border: ${theme.id === "dynamic-artwork" ? colors["color-border"] : safeBorder};
        --color-accent-contrast: ${accentContrastText};
        --color-accent-text: ${accentText};
        --color-accent-text-hover: ${accentTextHover};
      }
    `;

    this.applyGlassVars(resolvedBgMain, resolvedBgSidebar, resolvedBgPlayerbar);
  }
}

export const themeStore = new ThemeStore();
