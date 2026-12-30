import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { picardStore } from "../stores/picard.svelte";
import { showError } from "./actionError";

/**
 * Tooltip explaining why "Open in Picard" is disabled, or `undefined` when
 * the action can run. Unavailable Picard takes precedence over remote-only
 * selections.
 */
export function picardDisabledTooltip(allRemote: boolean): string | undefined {
  if (!picardStore.available) return i18n.t("picard.notFoundTooltip");
  if (allRemote) return i18n.t("picard.remoteNotSupportedTooltip");
  return undefined;
}

/**
 * Launches MusicBrainz Picard with the given songs' files (#367) — a
 * one-way handoff; Luminous's scanner/watcher picks up any tag changes
 * later. Surfaces the backend's "Picard not found" message (or any other
 * launch failure) as a toast rather than throwing into the caller.
 */
export async function openInPicard(songIds: number[]): Promise<void> {
  if (songIds.length === 0) return;
  try {
    await invoke("open_in_picard", { songIds });
  } catch (err) {
    showError(i18n.t("actionErrors.openPicard"), err);
  }
}

/**
 * Launches MusicBrainz Picard directly with file or folder paths (#1887) —
 * used when launching Picard from the Files view for folders or unindexed files.
 */
export async function openPathsInPicard(paths: string[]): Promise<void> {
  if (paths.length === 0) return;
  try {
    await invoke("open_paths_in_picard", { paths });
  } catch (err) {
    showError(i18n.t("actionErrors.openPicard"), err);
  }
}
