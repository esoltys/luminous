import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/**
 * Whether the Home card may suggest folders to add to the library, mirrored from the backend.
 *
 * The backend owns the flag (the Home card's "Hide suggestions" link changes it too), so a write
 * here never assumes it landed: `enabled` updates only when the backend emits
 * `library-folder-suggestions-changed` and the store rereads it. `enabled` is `null` until the
 * first read lands, so a toggle can show a disabled state instead of flashing a wrong one. Call
 * `start()` early (Settings → Sources does while mounted) so the value is settled before a modal
 * that shows it opens.
 */
class FolderSuggestionsStore {
  enabled = $state<boolean | null>(null);

  /**
   * Starts mirroring the backend: reads the flag now and again on every change event. Returns
   * the function that stops listening, for the caller's cleanup. Safe to call from several places.
   */
  start(): () => void {
    const unlisten = listen("library-folder-suggestions-changed", () => this.refresh());
    this.refresh();
    return () => {
      unlisten.then((fn) => fn());
    };
  }

  async refresh() {
    try {
      this.enabled = !(await invoke<boolean>("get_library_folder_suggestions_hidden"));
    } catch (err) {
      console.error("Failed to load the folder suggestions setting:", err);
    }
  }

  setEnabled(enabled: boolean) {
    invoke("set_library_folder_suggestions_hidden", { hidden: !enabled }).catch((err) =>
      console.error("Failed to change the folder suggestions setting:", err),
    );
  }

  /** Forgets every folder the user chose to ignore. Rejects if the backend refuses. */
  resetDismissals(): Promise<void> {
    return invoke("reset_library_folder_suggestion_dismissals");
  }
}

export const folderSuggestionsStore = new FolderSuggestionsStore();
