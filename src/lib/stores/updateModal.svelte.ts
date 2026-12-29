import { invoke } from "@tauri-apps/api/core";

export const DEFAULT_RELEASE_NOTES_URL = "https://github.com/esoltys/luminous/releases";

export interface HighlightSection {
  /** Release title, set only on the first section of each release in a combined file. */
  release: string | null;
  heading: string | null;
  bullets: string[];
}

export interface HeroImage {
  url: string;
  alt: string;
}

interface ReleaseHighlights {
  version: string;
  hero?: HeroImage | null;
  sections: HighlightSection[];
  release_url: string;
}

class UpdateModalStore {
  isOpen = $state(false);
  version = $state("");
  hero = $state<HeroImage | null>(null);
  sections = $state<HighlightSection[]>([]);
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
      hero: null,
      sections: [],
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
    this.hero = highlights.hero ?? null;
    this.sections = Array.isArray(highlights.sections) ? highlights.sections : [];
    this.releaseUrl = highlights.release_url || DEFAULT_RELEASE_NOTES_URL;
    this.isOpen = true;
  }

  dismiss(): void {
    this.isOpen = false;
  }
}

export const updateModalStore = new UpdateModalStore();
