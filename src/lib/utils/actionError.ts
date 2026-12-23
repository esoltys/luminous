import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";
import { formatCommandError } from "./frontendError";

/** What the user was doing when it failed; each has its own `actionErrors` message. */
export type FailedAction = "play" | "queue" | "addToPlaylist" | "createPlaylist" | "loadSongs";

/** The backend's `UserError` codes (`user_error.rs`), each translated at `errors.<key>`. */
const USER_ERROR_KEYS: Record<string, string> = {
  picard_not_found: "picardNotFound",
  picard_remote_only: "picardRemoteOnly",
  no_local_files: "noLocalFiles",
  nothing_to_open: "nothingToOpen",
  file_not_found: "fileNotFound",
  server_name_missing: "serverNameMissing",
  server_username_missing: "serverUsernameMissing",
  server_url_invalid: "serverUrlInvalid",
  server_password_missing: "serverPasswordMissing",
  server_api_key_missing: "serverApiKeyMissing",
  server_duplicate: "serverDuplicate",
};

/** The translated message for an expected failure, or `null` for any other error. */
export function userErrorMessage(err: unknown): string | null {
  const raw = formatCommandError(err);
  if (!raw.startsWith("{")) return null;
  try {
    const { code, ...details } = JSON.parse(raw);
    const key = Object.hasOwn(USER_ERROR_KEYS, code) ? USER_ERROR_KEYS[code] : undefined;
    return key ? i18n.t(`errors.${key}`, details) : null;
  } catch {
    return null;
  }
}

/**
 * What to tell the user about `err`. An expected failure explains itself;
 * anything else reads as `failed` (already translated, "Couldn't …"), with the
 * error's own text returned as `detail` and written to the log, never shown.
 */
export function describeError(failed: string, err: unknown): { text: string; detail?: string } {
  console.error(failed, err);
  const expected = userErrorMessage(err);
  if (expected) return { text: expected };
  const detail = formatCommandError(err);
  invoke("log_frontend_error", { message: `${failed} ${detail}` })?.catch(() => {});
  return { text: failed, detail };
}

/** `describeError` as an error notification, whose copy button includes the detail. */
export function showError(failed: string, err: unknown): void {
  const { text, detail } = describeError(failed, err);
  toastStore.error(text, detail);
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
