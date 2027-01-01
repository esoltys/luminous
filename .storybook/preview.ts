// First: installs the fake backend before the store modules below load.
import { setStoryReplies } from "./tauriMock";
import { DocsContainer, type DocsContainerProps } from "@storybook/addon-docs/blocks";
import type { Preview } from "@storybook/sveltekit";
import { createElement, useEffect, useState, type ReactNode } from "react";
import { GLOBALS_UPDATED } from "storybook/internal/core-events";
import { themes } from "storybook/theming";
import {
  appearanceGlobalTypes,
  appearanceInitialGlobals,
  applyAppearance,
  isLightThemeActive,
  parseAppearanceGlobalsFromSearch,
  pickAppearanceGlobals,
  type AppearanceGlobals,
} from "./appearance";
import { windowLayoutStore } from "../src/lib/stores/windowLayout.svelte";
import IconDefaults from "../src/lib/components/IconDefaults.svelte";
import "../src/app.css";
import "./preview.css";

const DOCS_GLOBALS_MESSAGE_TYPE = "luminous:storybook-docs-globals";
const DOCS_GLOBALS_WINDOW_KEY = "__LUMINOUS_DOCS_GLOBALS__";

/**
 * True when running inside a Docs page's nested `inline: false` story iframe.
 * The frame element lives in the Docs page's realm, so `instanceof` against
 * this frame's HTMLIFrameElement would fail; the id Storybook gives each
 * Docs story frame (`iframe--<storyId>`) identifies it instead.
 */
function isDocsStoryIframe(storyId?: string): boolean {
  const frameId = window.frameElement?.id;
  if (!frameId) return false;
  return storyId ? frameId === `iframe--${storyId}` : frameId.startsWith("iframe--");
}

function getParentDocsGlobals(): Partial<AppearanceGlobals> {
  try {
    const parentWindow = window.parent as unknown as Record<string, unknown>;
    const raw = parentWindow[DOCS_GLOBALS_WINDOW_KEY];
    if (raw && typeof raw === "object") {
      return pickAppearanceGlobals(raw as Record<string, unknown>);
    }
  } catch {
    // Cross-origin parent (should not happen in Storybook Docs).
  }
  return {};
}

function broadcastDocsGlobals(globals: Partial<AppearanceGlobals>) {
  (window as unknown as Record<string, unknown>)[DOCS_GLOBALS_WINDOW_KEY] = globals;
  const frames = document.querySelectorAll<HTMLIFrameElement>('iframe[id^="iframe--"]');
  for (const frame of frames) {
    frame.contentWindow?.postMessage(
      { type: DOCS_GLOBALS_MESSAGE_TYPE, globals },
      window.location.origin,
    );
  }
}

// Track which appearance globals the currently mounted `inline: false` story
// pins so live toolbar updates never clobber story-level overrides (such as
// `reducedMotion: "reduce"` on PlayerBar / Playing, reduced motion).
let activeStoryPinnedGlobals: Partial<AppearanceGlobals> = {};

if (isDocsStoryIframe()) {
  window.addEventListener("message", (event: MessageEvent) => {
    if (
      event.origin !== window.location.origin ||
      event.source !== window.parent ||
      event.data?.type !== DOCS_GLOBALS_MESSAGE_TYPE ||
      typeof event.data.globals !== "object" ||
      event.data.globals === null
    ) {
      return;
    }
    const incoming = pickAppearanceGlobals(event.data.globals as Record<string, unknown>);
    void applyAppearance({ ...incoming, ...activeStoryPinnedGlobals });
  });
}

/**
 * Returns the query string holding the manager toolbar's current `globals`
 * parameter. When embedded in the Storybook manager, the parent window's URL
 * is updated by the toolbar and is unaffected by the `GLOBALS_UPDATED` events
 * that nested `inline: false` story iframes emit on boot.
 */
function getToolbarSearch(): string {
  try {
    if (window.parent !== window) return window.parent.location.search;
  } catch {
    // Cross-origin parent: fall back to this frame's own URL.
  }
  return window.location.search;
}

/**
 * Syncs Storybook Docs's theme polarity (`themes.light` vs `themes.dark`) and
 * toolbar appearance globals (theme, artwork, direction, reduced motion) to
 * both the Docs page and its nested `inline: false` story iframes.
 */
function LuminousDocsContainer({
  context,
  children,
}: DocsContainerProps & { children?: ReactNode }) {
  const [isLight, setIsLight] = useState(() => isLightThemeActive());

  useEffect(() => {
    let active = true;
    const syncPolarity = () => {
      if (active) setIsLight(isLightThemeActive());
    };
    const syncFromToolbarUrl = () => {
      const picked = {
        ...appearanceInitialGlobals,
        ...parseAppearanceGlobalsFromSearch(getToolbarSearch()),
      };
      broadcastDocsGlobals(picked);
      // Storyless MDX pages (e.g. Introduction) and `inline: false` Docs pages
      // don't rerun story loaders on mount or toolbar changes, so apply here too.
      void applyAppearance(picked).then(syncPolarity);
    };
    const onGlobalsUpdated = () => {
      // Nested `inline: false` story iframes share Storybook's channel and emit
      // `GLOBALS_UPDATED` with default or story-pinned globals on boot, which
      // would clobber the Docs page. Reading the manager URL keeps the real
      // toolbar state authoritative for every event.
      syncFromToolbarUrl();
    };
    syncFromToolbarUrl();
    const observer = new MutationObserver(syncPolarity);
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["style"],
    });
    context.channel.on(GLOBALS_UPDATED, onGlobalsUpdated);
    return () => {
      active = false;
      observer.disconnect();
      context.channel.off(GLOBALS_UPDATED, onGlobalsUpdated);
    };
  }, [context.channel]);

  return createElement(
    DocsContainer,
    { context, theme: isLight ? themes.light : themes.dark },
    children,
  );
}

/**
 * Shrinks a story's own frame on its Docs page to the window size the story
 * pins (`globals.viewport`), so layout that follows the window, such as the
 * PlayerBar tiers and playbar-only mode, shows there as it does on the canvas.
 * The viewport toolbar only resizes the canvas; a Docs page gives each
 * `inline: false` story a frame as wide as the page. A frame is only ever made
 * smaller, never larger than the page leaves room for. Inline stories have no
 * frame of their own and are left as they are.
 */
function fitDocsFrameToViewport(
  storyId: string,
  viewport: string | undefined,
  parameters: Record<string, unknown>,
) {
  if (!viewport || !isDocsStoryIframe(storyId)) return;
  const frame = window.frameElement;
  const options = (parameters.viewport as { options?: Record<string, ViewportOption> } | undefined)
    ?.options;
  const size = options?.[viewport]?.styles;
  const box = frame?.parentElement;
  if (!size || !box) return;
  const width = Math.min(parseFloat(size.width), box.parentElement?.clientWidth ?? Infinity);
  const height = Math.min(parseFloat(size.height), box.clientHeight);
  box.style.width = `${width}px`;
  box.style.height = `${height}px`;
}

interface ViewportOption {
  styles: { width: string; height: string };
}

const preview: Preview = {
  // A Docs page for every component: its description, a props table from its
  // TypeScript Props, and each story with its source.
  tags: ["autodocs"],
  // Theme, artwork, text direction and reduced-motion toolbar
  // controls (see ./appearance.ts).
  globalTypes: appearanceGlobalTypes,
  initialGlobals: appearanceInitialGlobals,
  loaders: [
    ({ globals }) => {
      if (isDocsStoryIframe()) {
        // Nested `inline: false` Docs iframes only receive story-level globals
        // merged over initial defaults, not the toolbar state from the manager.
        // Detect story-pinned overrides so live toolbar updates never clobber them.
        const picked = pickAppearanceGlobals(globals);
        const pinned: Partial<AppearanceGlobals> = {};
        for (const [key, value] of Object.entries(picked) as [keyof AppearanceGlobals, string][]) {
          if (value !== appearanceInitialGlobals[key]) pinned[key] = value;
        }
        activeStoryPinnedGlobals = pinned;
        return applyAppearance({ ...getParentDocsGlobals(), ...pinned });
      }
      return applyAppearance(globals);
    },
    // Sync before story mount (outside Svelte's render pass) so breakpoint
    // getters match a viewport-pinned story immediately without a resize transition.
    () => {
      windowLayoutStore.syncViewport();
    },
  ],
  decorators: [
    (Story, context) => {
      const replies = context.parameters.ipc as Record<string, unknown> | undefined;
      // A Docs page renders its inline stories one after another in a single
      // frame, and they all share the one fake backend (./tauriMock.ts): each render
      // replaces the replies, so a story's own replies would end up applied
      // to whichever story rendered last. A story with replies needs a frame
      // of its own there.
      const inlineOnDocsPage =
        context.viewMode === "docs" && context.parameters.docs?.story?.inline !== false;
      if (replies && inlineOnDocsPage) {
        console.error(
          `[storybook] "${context.title} / ${context.name}" sets parameters.ipc but renders inline on its Docs page, where stories share one backend. Add parameters.docs.story.inline = false to give it its own frame.`,
        );
      }
      setStoryReplies(replies ?? {});
      return Story();
    },
    (Story, context) => {
      fitDocsFrameToViewport(context.id, context.globals.viewport?.value, context.parameters);
      return Story();
    },
    // The app shell's icon defaults (duotone, decorative), so icons draw and
    // read as they do in the app.
    () => ({ Component: IconDefaults }),
  ],
  parameters: {
    // Window sizes at Luminous's own layout tiers (src/lib/constants.ts), in
    // place of phone and tablet presets: the app is a resizable desktop
    // window, and its breakpoints follow the window width.
    viewport: {
      options: {
        miniplayer: {
          name: "Miniplayer (300 x 360)",
          styles: { width: "300px", height: "360px" },
          type: "desktop",
        },
        narrow: {
          name: "Narrow window (480)",
          styles: { width: "480px", height: "760px" },
          type: "desktop",
        },
        compact: {
          name: "Compact window (700, no right panel)",
          styles: { width: "700px", height: "760px" },
          type: "desktop",
        },
        medium: {
          name: "Medium window (900)",
          styles: { width: "900px", height: "760px" },
          type: "desktop",
        },
        expanded: {
          name: "Expanded window (1040, no spectrum)",
          styles: { width: "1040px", height: "760px" },
          type: "desktop",
        },
        short: {
          name: "Short window (1280 x 140, playbar only)",
          styles: { width: "1280px", height: "140px" },
          type: "desktop",
        },
        wide: {
          name: "Wide window (1280)",
          styles: { width: "1280px", height: "800px" },
          type: "desktop",
        },
      },
    },
    // Docs pages follow the active Luminous theme's polarity so components and
    // Docs chrome stay legible on both light and dark themes.
    docs: { container: LuminousDocsContainer },
    layout: "centered",
    backgrounds: { disable: true },
    controls: { expanded: true },
    // axe checks against WCAG 2.2 AA (docs/UI_CONVENTIONS.md). "error" fails
    // the story's test in `bun run test:a11y` on any violation; the Storybook
    // panel shows the same results while browsing. A story with a known
    // violation turns that one rule off with a11yWaivers()
    // (src/lib/testing/a11yWaivers.ts), naming the issue that fixes it.
    a11y: {
      test: "error",
      options: {
        runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
      },
    },
  },
};

export default preview;
