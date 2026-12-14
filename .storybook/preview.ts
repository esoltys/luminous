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
} from "./appearance";
import { windowLayoutStore } from "../src/lib/stores/windowLayout.svelte";
import IconDefaults from "../src/lib/components/IconDefaults.svelte";
import "../src/app.css";
import "./preview.css";

/**
 * Syncs Storybook Docs's theme polarity (`themes.light` vs `themes.dark`) to
 * the active Luminous theme so headings, arg tables, and code blocks stay
 * legible when the Theme toolbar switches between light and dark themes.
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
    const onGlobalsUpdated = ({ globals }: { globals: Record<string, unknown> }) => {
      // Storyless MDX pages (e.g. Introduction) don't rerun story loaders on
      // toolbar changes, so applyAppearance here as well (idempotent).
      void applyAppearance(globals).then(syncPolarity);
    };
    syncPolarity();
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
  // The frame element lives in the Docs page's realm, so `instanceof` against
  // this frame's HTMLIFrameElement would always fail; the id Storybook gives
  // a story's Docs frame identifies it instead.
  const frame = window.frameElement;
  if (!viewport || frame?.id !== `iframe--${storyId}`) return;
  const options = (parameters.viewport as { options?: Record<string, ViewportOption> } | undefined)
    ?.options;
  const size = options?.[viewport]?.styles;
  const box = frame.parentElement;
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
    ({ globals }) => applyAppearance(globals),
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
