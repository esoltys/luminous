import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";

/** What the user was doing when it failed; each has its own `actionErrors` message. */
export type FailedAction = "play" | "queue" | "addToPlaylist" | "createPlaylist" | "loadSongs";

/**
 * Runs a play, queue or playlist action and, if it throws, says so in an error
 * notification naming `name` (the playlist for `addToPlaylist`, otherwise the
 * thing acted on). The error is logged and not rethrown.
 *
 * Wrapping twice is safe: the inner wrapper reports the failure and swallows
 * it, so there is still one notification. The same goes for
 * `playerStore.playSongs`, which reports its own failed start.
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
