import type { Preview } from "@storybook/sveltekit";
import { addons } from "storybook/preview-api";
import { UPDATE_GLOBALS } from "storybook/internal/core-events";
import { i18n } from "../src/lib/stores/i18n.svelte";
import {
  buildExtractedColors,
  PREDEFINED_THEMES,
  themeStore,
} from "../src/lib/stores/theme.svelte";
import { localeLabel, type Locale } from "../src/lib/locales";
import { ARTWORK_FIXTURES } from "../src/lib/testing/artworkFixtures";
import { REDUCED_MOTION_ATTRIBUTE } from "../src/lib/utils/motion";

/**
 * Toolbar controls that show a story the way users see it: theme, colour
 * scheme, album artwork, locale and reduced motion. Each one drives the app's
 * own stores, so a story shows the live theme derivation (contrast clamps,
 * artwork-derived surfaces), not a snapshot of it.
 */

/** Locales in the toolbar: the two base languages, plus Arabic for right-to-left layout. */
const STORY_LOCALES: readonly Locale[] = ["en-CA", "fr-CA", "ar"];

export const appearanceGlobalTypes: NonNullable<Preview["globalTypes"]> = {
  theme: {
    description: "Colour theme. Any theme but ✨ Luminous clears the artwork.",
    toolbar: {
      title: "Theme",
      icon: "paintbrush",
      items: PREDEFINED_THEMES.map((t) => ({ value: t.id, title: t.name })),
      dynamicTitle: true,
    },
  },
  colorScheme: {
    description: "Light or dark, as the System theme resolves it. Other themes ignore it.",
    toolbar: {
      title: "Colour scheme",
      icon: "contrast",
      items: [
        { value: "dark", title: "Dark" },
        { value: "light", title: "Light" },
        { value: "system", title: "Follow OS" },
      ],
      dynamicTitle: true,
    },
  },
  artwork: {
    description: "Album cover ✨ Luminous takes its colours from. Picking one selects ✨ Luminous.",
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
  locale: {
    description: "UI language. Arabic lays the story out right-to-left.",
    toolbar: {
      title: "Language",
      icon: "globe",
      items: STORY_LOCALES.map((tag) => ({ value: tag, title: localeLabel(tag) })),
      dynamicTitle: true,
    },
  },
  // The root attribute only adds reduction (see src/lib/utils/motion.ts), so
  // "Follow OS" rather than "Off". It reaches Svelte transitions through
  // motion.ts and the effects in animations.css; the component-scoped
  // `@media (prefers-reduced-motion)` blocks (AddonActionButton, FileBrowser,
  // SalmonRunWinner, +layout) follow only the OS setting.
  reducedMotion: {
    description: "Reduced motion, as with the OS accessibility setting.",
    toolbar: {
      title: "Motion",
      icon: "transfer",
      items: [
        { value: "system", title: "Motion: follow OS" },
        { value: "reduce", title: "Motion: reduce" },
      ],
      dynamicTitle: true,
    },
  },
};

export const appearanceInitialGlobals = {
  theme: "system",
  // Dark rather than the OS, to match the Docs pages' dark chrome.
  colorScheme: "dark",
  artwork: "none",
  locale: "en-CA",
  reducedMotion: "system",
};

type AppearanceGlobals = typeof appearanceInitialGlobals;

/** The one theme album artwork shows through (✨ Luminous). */
const ARTWORK_THEME_ID = "dynamic-artwork";

function updateGlobals(globals: Partial<AppearanceGlobals>) {
  addons.getChannel().emit(UPDATE_GLOBALS, { globals });
}

// What was last applied, so moving between stories with the same toolbar
// settings doesn't rerun the theme crossfade or reload a catalogue.
let applied: Partial<AppearanceGlobals> = {};

/** Paints the defaults once, before the first story. */
export function initAppearance() {
  // Stories never call themeStore.init(), which is what normally starts this.
  themeStore.watchSystemColorScheme();
  themeStore.applyActiveTheme();
}

/**
 * Applies whichever toolbar globals changed since the last story render.
 * Async so a story only renders once its locale catalogue has loaded.
 */
export async function applyAppearance(globals: Partial<AppearanceGlobals>) {
  const next = { ...appearanceInitialGlobals, ...globals };
  const changed = (key: keyof AppearanceGlobals) => applied[key] !== next[key];

  // Artwork only shows through ✨ Luminous, so the two controls move together:
  // picking a cover selects ✨ Luminous, and picking another theme drops the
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

  if (changed("locale")) await i18n.setLocale(next.locale as Locale);

  if (changed("colorScheme")) {
    await themeStore.setColorSchemeMode(next.colorScheme as "light" | "dark" | "system");
  }

  // Artwork before the theme, so switching to ✨ Luminous paints with it.
  if (changed("artwork")) {
    const fixture = ARTWORK_FIXTURES.find((f) => f.id === next.artwork);
    if (fixture) themeStore.applyArtworkColors(buildExtractedColors(fixture.counts));
    else themeStore.resetArtworkColors();
  }

  if (themeStore.activeThemeId !== next.theme) await themeStore.setTheme(next.theme);

  applied = next;
}
