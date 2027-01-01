import { invoke } from "@tauri-apps/api/core";
import { TOAST_DURATION_MS } from "../constants";
import { en } from "../locales/en";
import { i18n } from "../stores/i18n.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { toastStore, type ToastAction } from "../stores/toast.svelte";
import { formatCommandError } from "./frontendError";

/** What the user was doing when it failed; each has its own `actionErrors` message. */
export type FailedAction = "play" | "queue" | "addToPlaylist" | "createPlaylist" | "loadSongs";

/** The backend `UserError` behind an expected failure, or `null` for any other error. */
export function userError(err: unknown): { code: string } | null {
  const raw = formatCommandError(err);
  if (!raw.startsWith("{")) return null;
  try {
    const { code, ...details } = JSON.parse(raw);
    return Object.hasOwn(en.errors, code) ? { code, ...details } : null;
  } catch {
    return null;
  }
}

/** The translated message for an expected failure, or `null` for any other error. */
export function userErrorMessage(err: unknown): string | null {
  const error = userError(err);
  // A `UserError` code (`user_error.rs`) is its own `errors.*` key.
  return error && i18n.t(`errors.${error.code}`, error);
}

/**
 * What to tell the user about `err`. An expected failure explains itself;
 * anything else reads as `failed` (already translated, "Couldn't …"), with the
 * error's own text returned as `detail` and written to the log, never shown.
 */
function describeError(failed: string, err: unknown): { text: string; detail?: string } {
  console.error(failed, err);
  const expected = userErrorMessage(err);
  if (expected) return { text: expected };
  const detail = formatCommandError(err);
  invoke("log_frontend_error", { message: `${failed} ${detail}` })?.catch(() => {});
  return { text: failed, detail };
}

/**
 * `describeError` as an error notification, whose copy button includes the detail,
 * with `action` as its button. Returns the toast's id.
 */
export function showError(failed: string, err: unknown, action?: ToastAction): number {
  const { text, detail } = describeError(failed, err);
  return toastStore.error(text, detail, action);
}

/** Expected failures that pass by themselves, so a task ending in one isn't a fault. */
const PASSING_OUTAGES = new Set(["musicBrainzUnavailable"]);

/**
 * `describeError` as the end of the running task `taskId`: its failure, or for an
 * outage that passes by itself, an ordinary notification that follows the user's
 * setting for background tasks.
 */
export function failTaskWithError(taskId: string, failed: string, err: unknown): void {
  const expected = userError(err);
  if (expected && PASSING_OUTAGES.has(expected.code)) {
    tasksStore.clearTask(taskId);
    toastStore.channel("tasks").show(userErrorMessage(err)!, "info", TOAST_DURATION_MS);
    return;
  }
  const { text, detail } = describeError(failed, err);
  tasksStore.failTask(taskId, text, undefined, detail);
}

/**
 * Runs a play, queue or playlist action and, if it throws, says so in an error
 * notification naming `name` (the playlist for `addToPlaylist`, otherwise the
 * thing acted on). The error is not rethrown.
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
    showError(i18n.t(`actionErrors.${action}`, { name }), err);
  }
}
