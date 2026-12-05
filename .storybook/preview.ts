import type { Preview } from "@storybook/sveltekit";
import { mockIPC } from "@tauri-apps/api/mocks";
import { themes } from "storybook/theming";
import { ipcFixture } from "../src/lib/testing/tauriFixtures";
import "../src/app.css";

// Stories run with no Tauri backend. Every invoke() is answered from the
// fixture table shared with Vitest; a story that needs other data sets
// `parameters.ipc` to a map of command -> reply, which wins over the default.
// Installed here, at module load, so it is in place before any store a story
// imports gets a chance to call the backend.
let storyReplies: Record<string, unknown> = {};

mockIPC(
  (cmd, args) => {
    if (cmd in storyReplies) return storyReplies[cmd];
    const reply = ipcFixture(cmd, args);
    if (reply === undefined) {
      console.error(
        `[storybook] invoke("${cmd}") has no fixture. Add one to src/lib/testing/tauriFixtures.ts, or set parameters.ipc in the story.`,
      );
      return null;
    }
    return reply;
  },
  { shouldMockEvents: true },
);

const preview: Preview = {
  // A Docs page for every component: its description, a props table from its
  // TypeScript Props, and each story with its source.
  tags: ["autodocs"],
  // Paint the default theme the way the app does at boot, so the CSS vars
  // ThemeStore writes at runtime (glass surfaces, colour-scheme hints) are set,
  // not just the first-paint fallbacks in app.css. Imported here rather than at
  // the top so the IPC mock above is already installed when the store loads.
  async beforeAll() {
    const { themeStore } = await import("../src/lib/stores/theme.svelte");
    themeStore.applyActiveTheme();
  },
  decorators: [
    (Story, context) => {
      const replies = context.parameters.ipc as Record<string, unknown> | undefined;
      // A Docs page renders its inline stories one after another in a single
      // frame, and they all share the one fake backend above: each render
      // replaces `storyReplies`, so a story's own replies would end up applied
      // to whichever story rendered last. A story with replies needs a frame
      // of its own there.
      const inlineOnDocsPage =
        context.viewMode === "docs" && context.parameters.docs?.story?.inline !== false;
      if (replies && inlineOnDocsPage) {
        console.error(
          `[storybook] "${context.title} / ${context.name}" sets parameters.ipc but renders inline on its Docs page, where stories share one backend. Add parameters.docs.story.inline = false to give it its own frame.`,
        );
      }
      storyReplies = replies ?? {};
      return Story();
    },
  ],
  parameters: {
    // Window sizes at Luminous's own layout tiers (src/lib/constants.ts), in
    // place of phone and tablet presets: the app is a resizable desktop
    // window, and its breakpoints follow the window width.
    viewport: {
      options: {
        narrow: {
          name: "Narrow window (480)",
          styles: { width: "480px", height: "760px" },
          type: "desktop",
        },
        medium: {
          name: "Medium window (900)",
          styles: { width: "900px", height: "760px" },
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
    // Docs pages in Storybook's dark theme, close to Luminous's default
    // surface, so components drawn for a dark window don't sit on white.
    docs: { theme: themes.dark },
    layout: "centered",
    backgrounds: { disable: true },
    controls: { expanded: true },
  },
};

export default preview;
