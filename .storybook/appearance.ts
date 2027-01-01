import type { Preview } from "@storybook/sveltekit";
import { addons } from "storybook/preview-api";
import { UPDATE_GLOBALS } from "storybook/internal/core-events";
import { i18n } from "../src/lib/stores/i18n.svelte";
import {
  buildExtractedColors,
  PREDEFINED_THEMES,
  themeStore,
} from "../src/lib/stores/theme.svelte";
import type { Locale } from "../src/lib/locales";
import { ARTWORK_FIXTURES } from "../src/lib/testing/artworkFixtures";
import { isLightColor } from "../src/lib/utils/colorUtils";
import { REDUCED_MOTION_ATTRIBUTE } from "../src/lib/utils/motion";

/**
 * Toolbar controls that show a story the way users see it: theme (System light
 * or dark, or a fixed theme), album artwork, text direction and reduced motion.
 * Each one drives the app's own stores, so a story shows the live theme
 * derivation (contrast clamps, artwork-derived surfaces), not a snapshot of it.
 */

/**
 * Text direction, set the way the app sets it: by switching the UI locale,
 * which also sets `<html dir>`. Right-to-left uses Arabic, so its text is
 * Arabic too wherever a story's strings are translated.
 */
const DIRECTION_LOCALES = { ltr: "en-CA", rtl: "ar" } as const satisfies Record<string, Locale>;

const SYSTEM_THEME_ID = "system";
const SYSTEM_LIGHT = "system-light";
const SYSTEM_DARK = "system-dark";

/** A Theme toolbar value as the theme id and, for System, its pinned colour scheme. */
function resolveThemeValue(value: string): { id: string; scheme?: "light" | "dark" } {
  if (value === SYSTEM_LIGHT) return { id: SYSTEM_THEME_ID, scheme: "light" };
  if (value === SYSTEM_DARK) return { id: SYSTEM_THEME_ID, scheme: "dark" };
  return { id: value };
}

export const appearanceGlobalTypes: NonNullable<Preview["globalTypes"]> = {
  theme: {
    description: "Colour theme. Any theme but Luminous clears the artwork.",
    toolbar: {
      title: "Theme",
      icon: "paintbrush",
      // The System theme appears twice, pinned to each colour scheme, since
      // that theme alone resolves to light or dark.
      items: PREDEFINED_THEMES.flatMap((t) =>
        t.id === SYSTEM_THEME_ID
          ? [
              { value: SYSTEM_LIGHT, title: `${t.name}: Light` },
              { value: SYSTEM_DARK, title: `${t.name}: Dark` },
            ]
          : [{ value: t.id, title: t.name }],
      ),
      dynamicTitle: true,
    },
  },
  artwork: {
    description: "Album cover Luminous takes its colours from. Picking one selects Luminous.",
    toolbar: {
      title: "Artwork",
      icon: "photo",
      items: [
        { value: "none", title: "No artwork" },
        ...ARTWORK_FIXTURES.map((f) => ({ value: f.id, title: f.name })),
      ],
      dynamicTitle: true,
    },
  },
  direction: {
    description: "Text direction. Right-to-left switches the UI to Arabic.",
    toolbar: {
      title: "Direction",
      icon: "globe",
      items: [
        { value: "ltr", title: "Left-to-right" },
        { value: "rtl", title: "Right-to-left" },
      ],
      dynamicTitle: true,
    },
  },
  // "Full" removes the root attribute; it can't cancel an OS "reduce motion"
  // setting (see src/lib/utils/motion.ts), so with that on, motion stays
  // reduced. The attribute reaches Svelte transitions through motion.ts and
  // the effects in animations.css; the component-scoped
  // `@media (prefers-reduced-motion)` blocks (AddonActionButton, FileBrowser,
  // SalmonRunWinner, +layout) follow only the OS setting.
  reducedMotion: {
    description: "Reduced motion, as with the OS accessibility setting.",
    toolbar: {
      title: "Motion",
      icon: "transfer",
      items: [
        { value: "full", title: "Motion: full" },
        { value: "reduce", title: "Motion: reduce" },
      ],
      dynamicTitle: true,
    },
  },
};

export const appearanceInitialGlobals = {
  // Dark, to match the Docs pages' dark chrome.
  theme: SYSTEM_DARK,
  artwork: "none",
  direction: "ltr",
  reducedMotion: "full",
};

export type AppearanceGlobals = typeof appearanceInitialGlobals;

const APPEARANCE_GLOBAL_KEYS = Object.keys(appearanceInitialGlobals) as (keyof AppearanceGlobals)[];

/** Extracts only the string-valued appearance toolbar globals from a globals record. */
export function pickAppearanceGlobals(
  globals: Record<string, unknown>,
): Partial<AppearanceGlobals> {
  const picked: Partial<AppearanceGlobals> = {};
  for (const key of APPEARANCE_GLOBAL_KEYS) {
    const value = globals[key];
    if (typeof value === "string") picked[key] = value;
  }
  return picked;
}

/**
 * Parses Storybook's `globals=key:value;key2:value2` URL parameter and keeps
 * only the appearance toolbar keys.
 */
export function parseAppearanceGlobalsFromSearch(search: string): Partial<AppearanceGlobals> {
  const raw = new URLSearchParams(search).get("globals");
  if (!raw) return {};
  const parsed: Record<string, unknown> = {};
  for (const entry of raw.split(";")) {
    const sep = entry.indexOf(":");
    if (sep <= 0) continue;
    parsed[entry.slice(0, sep)] = entry.slice(sep + 1);
  }
  return pickAppearanceGlobals(parsed);
}

/** The one theme album artwork shows through (Luminous). */
const ARTWORK_THEME_ID = "dynamic-artwork";

function updateGlobals(globals: Partial<AppearanceGlobals>) {
  addons.getChannel().emit(UPDATE_GLOBALS, { globals });
}

// What was last applied, so moving between stories with the same toolbar
// settings doesn't rerun the theme crossfade or reload a catalogue.
let applied: Partial<AppearanceGlobals> = {};

/**
 * Applies whichever toolbar globals changed since the last story render; the
 * first call always paints the theme, as the app does at boot, so the CSS vars
 * ThemeStore writes at runtime are set rather than the design tokens' first-paint
 * fallbacks. Async so a story only renders once its locale catalogue has loaded.
 */
export async function applyAppearance(globals: Partial<AppearanceGlobals>) {
  const firstRun = Object.keys(applied).length === 0;
  const next = { ...appearanceInitialGlobals, ...globals };
  const changed = (key: keyof AppearanceGlobals) => applied[key] !== next[key];

  // Artwork only shows through Luminous, so the two controls move together:
  // picking a cover selects Luminous, and picking another theme drops the
  // cover. Decided by whichever one the user just changed, and written back to
  // the toolbar so it always names what is painted.
  if (changed("artwork") && next.artwork !== "none" && next.theme !== ARTWORK_THEME_ID) {
    next.theme = ARTWORK_THEME_ID;
    updateGlobals({ theme: next.theme });
  } else if (changed("theme") && next.theme !== ARTWORK_THEME_ID && next.artwork !== "none") {
    next.artwork = "none";
    updateGlobals({ artwork: next.artwork });
  }

  if (changed("reducedMotion")) {
    if (next.reducedMotion === "reduce") {
      document.documentElement.setAttribute(REDUCED_MOTION_ATTRIBUTE, "reduce");
    } else {
      document.documentElement.removeAttribute(REDUCED_MOTION_ATTRIBUTE);
    }
  }

  if (changed("direction")) {
    await i18n.setLocale(DIRECTION_LOCALES[next.direction as keyof typeof DIRECTION_LOCALES]);
  }

  // Artwork before the theme, so switching to Luminous paints with it.
  if (changed("artwork")) {
    const fixture = ARTWORK_FIXTURES.find((f) => f.id === next.artwork);
    if (fixture) themeStore.applyArtworkColors(buildExtractedColors(fixture.counts));
    else themeStore.resetArtworkColors();
  }

  const theme = resolveThemeValue(next.theme);
  if (theme.scheme && themeStore.colorSchemeMode !== theme.scheme) {
    await themeStore.setColorSchemeMode(theme.scheme);
  }
  if (firstRun || themeStore.activeThemeId !== theme.id) await themeStore.setTheme(theme.id);

  applied = next;
}

/** True when the currently active Luminous theme's main surface is light. */
export function isLightThemeActive(): boolean {
  return isLightColor(themeStore.resolvedColors["bg-main"]);
}
