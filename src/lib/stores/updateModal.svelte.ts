import { invoke } from "@tauri-apps/api/core";

export const DEFAULT_RELEASE_NOTES_URL = "https://github.com/esoltys/luminous/releases";

interface ReleaseHighlights {
  version: string;
  bullets: string[];
  release_url: string;
}

class UpdateModalStore {
  isOpen = $state(false);
  version = $state("");
  bullets = $state<string[]>([]);
  releaseUrl = $state(DEFAULT_RELEASE_NOTES_URL);

  /**
   * Fetches release highlights for `version` from the backend and opens the
   * post-update modal. Network or parse failures are absorbed so the modal
   * still opens with its fallback copy and release-notes link.
   */
  async showForVersion(version: string, locale?: string): Promise<void> {
    if (!version) return;

    let highlights: ReleaseHighlights = {
      version,
      bullets: [],
      release_url: DEFAULT_RELEASE_NOTES_URL,
    };

    try {
      const fetched = await invoke<ReleaseHighlights>("fetch_release_highlights", {
        version,
        locale,
      });
      if (fetched) {
        highlights = fetched;
      }
    } catch {
      // Absorb invoke errors (e.g. non-Tauri contexts) and fall back cleanly.
    }

    this.version = highlights.version || version;
    this.bullets = Array.isArray(highlights.bullets) ? highlights.bullets : [];
    this.releaseUrl = highlights.release_url || DEFAULT_RELEASE_NOTES_URL;
    this.isOpen = true;
  }

  dismiss(): void {
    this.isOpen = false;
  }
}

export const updateModalStore = new UpdateModalStore();
