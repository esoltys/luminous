import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";

/** What the user was doing when it failed; each has its own `actionErrors` message. */
export type FailedAction = "play" | "queue" | "addToPlaylist" | "createPlaylist" | "loadSongs";

/**
 * Runs a play, queue or playlist action and, if it throws, says so in an error
 * notification naming `name` (the playlist for `addToPlaylist`, otherwise the
 * thing acted on). The error is logged and not rethrown.
 *
 * Wrap the action once, at the outermost point: a failure `run` already
 * reports itself (as `playerStore.playSongs` does) never reaches this.
 */
export async function withFailureToast(
  action: FailedAction,
  name: string,
  run: () => Promise<unknown>,
): Promise<void> {
  try {
    await run();
  } catch (err) {
    console.error(`${action} failed for "${name}":`, err);
    toastStore.show(i18n.t(`actionErrors.${action}`, { name }), "error");
  }
}
