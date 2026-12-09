import { addons } from "storybook/preview-api";
import { UPDATE_STORY_ARGS } from "storybook/internal/core-events";

/**
 * Writes a value the user picked in a story back into that story's args, so a
 * controlled component (one whose parent owns its value) keeps the Storybook
 * Controls panel in step with what it shows.
 *
 * Inline stories in `@storybook/addon-docs` `<Stories />` blocks do not
 * re-render on `UPDATE_STORY_ARGS` alone; wrap controlled story templates in
 * `ControlledStory.svelte` so they remain interactive in Docs as well as Canvas.
 */
export function updateArgs(context: { id: string }, updatedArgs: Record<string, unknown>): void {
  addons.getChannel().emit(UPDATE_STORY_ARGS, { storyId: context.id, updatedArgs });
}
