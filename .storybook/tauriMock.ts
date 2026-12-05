import { mockIPC } from "@tauri-apps/api/mocks";
import { ipcFixture } from "../src/lib/testing/tauriFixtures";

// Stories run with no Tauri backend. Every invoke() is answered from the
// fixture table shared with Vitest; a story that needs other data sets
// `parameters.ipc` to a map of command -> reply, which wins over the default.
// A module of its own, imported first by preview.ts, so the mock is installed
// before any store module preview.ts imports gets a chance to call the backend.
let storyReplies: Record<string, unknown> = {};

/** Replies for the story about to render; `{}` falls back to the fixtures. */
export function setStoryReplies(replies: Record<string, unknown>) {
  storyReplies = replies;
}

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
