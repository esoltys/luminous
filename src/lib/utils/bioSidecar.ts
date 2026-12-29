import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";

export type BioTargetType = "artist" | "album";

/**
 * Opens an artist's `artist.md` or album's `album.md` sidecar file in the OS
 * default editor. The backend creates the file from `currentContent` if it
 * does not exist yet on disk. Shows an info toast on success or an error toast
 * on failure, and returns whether opening succeeded.
 */
export async function openBioFile(
  targetType: BioTargetType,
  targetKey: string,
  currentContent: string,
): Promise<boolean> {
  const command = targetType === "artist" ? "open_artist_bio_file" : "open_album_bio_file";
  const argKey = targetType === "artist" ? "artist" : "album";
  try {
    await invoke(command, {
      [argKey]: targetKey,
      currentContent,
    });
    toastStore.show(i18n.t("markdownEditor.openedToast", {}, "Opened in external editor"), "info");
    return true;
  } catch (e) {
    console.error("Failed to open external editor:", e);
    toastStore.show(typeof e === "string" ? e : i18n.t("markdownEditor.openErrorToast"), "error");
    return false;
  }
}
