import type { Preview } from "@storybook/sveltekit";
import { mockIPC } from "@tauri-apps/api/mocks";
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
      storyReplies = (context.parameters.ipc as Record<string, unknown>) ?? {};
      return Story();
    },
  ],
  parameters: {
    layout: "centered",
    backgrounds: { disable: true },
    controls: { expanded: true },
  },
};

export default preview;
