import { addons } from "storybook/preview-api";
import { UPDATE_STORY_ARGS } from "storybook/internal/core-events";

/**
 * Writes a value the user picked in a story back into that story's args, so a
 * controlled component (one whose parent owns its value) can be clicked in
 * Storybook and the Controls panel stays in step with what it shows.
 *
 * Call it from the component's change callback in a story template, with the
 * template's story context: `onChange={(mode) => updateArgs(context, { mode })}`.
 */
export function updateArgs(context: { id: string }, updatedArgs: Record<string, unknown>): void {
  addons.getChannel().emit(UPDATE_STORY_ARGS, { storyId: context.id, updatedArgs });
}
