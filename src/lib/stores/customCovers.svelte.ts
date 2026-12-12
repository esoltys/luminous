import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { customCoverKey, type CoverTarget } from "../types/coverTarget";
import { getCoverArtUrl, type SupportedExtensions } from "../types";
import { createEventScope } from "../utils/eventScope";
import { i18n } from "./i18n.svelte";
import { toastStore } from "./toast.svelte";

interface CustomCoverRow {
  kind: string;
  key: string;
  filename: string;
}

/** Fallback for when the backend's authoritative image list can't be fetched. */
export const DEFAULT_IMAGE_EXTENSIONS = ["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/**
 * User-chosen cover art for artists, playlists and radio stations (#2748), plus the actions that
 * change it. Albums carry their custom art on the album item, so they are only changed here.
 *
 * Follows the backend: every change arrives as `cover-art-changed`, and this store reloads from
 * `get_custom_covers` rather than assuming what a command did.
 */
export class CustomCoversStore {
  private filenames = $state<Record<string, string>>({});
  private events = createEventScope(import.meta.hot);

  constructor() {
    void this.init();
  }

  private async init() {
    try {
      await this.events.listen("cover-art-changed", () => void this.reload());
      await this.reload();
    } catch (err) {
      console.error("Failed to initialize CustomCoversStore:", err);
    }
  }

  private async reload() {
    const rows = await invoke<CustomCoverRow[]>("get_custom_covers");
    const next: Record<string, string> = {};
    for (const row of rows) next[`${row.kind}:${row.key.toLowerCase()}`] = row.filename;
    this.filenames = next;
  }

  /**
   * The webview URL of an artist's, playlist's or radio station's custom cover, or null. The URL
   * changes with the image (the filename is a content hash), so no cache busting is needed.
   */
  urlFor(target: CoverTarget): string | null {
    const key = customCoverKey(target);
    const filename = key ? this.filenames[key] : undefined;
    return filename ? getCoverArtUrl(`luminous-art://${filename}`) : null;
  }

  /** The image file extensions accepted as cover art, from the backend. */
  async loadImageExtensions(): Promise<string[]> {
    try {
      const { images } = await invoke<SupportedExtensions>("get_supported_extensions");
      return images ?? DEFAULT_IMAGE_EXTENSIONS;
    } catch {
      return DEFAULT_IMAGE_EXTENSIONS;
    }
  }

  /** The stored filename of any target's custom cover, albums included. */
  async currentFilename(target: CoverTarget): Promise<string | null> {
    return invoke<string | null>("get_custom_cover_art", { target });
  }

  /** The webview URL of any target's custom cover, albums included. */
  async currentUrl(target: CoverTarget): Promise<string | null> {
    const filename = await this.currentFilename(target);
    return filename ? getCoverArtUrl(`luminous-art://${filename}`) : null;
  }

  /** Sets the cover from an image file; reports a failure to the user. Returns whether it worked. */
  async set(target: CoverTarget, filePath: string): Promise<boolean> {
    try {
      await invoke("set_custom_cover_art", { target, filePath });
      return true;
    } catch (err) {
      toastStore.show(
        i18n.t("coverArt.setFailed", { error: String(err) }, `Couldn't set the cover art: ${err}`),
        "error",
      );
      return false;
    }
  }

  /** Asks for an image with the native picker, then sets it. The picker is the confirmation. */
  async chooseAndSet(target: CoverTarget): Promise<void> {
    const extensions = await this.loadImageExtensions();
    const picked = await open({
      multiple: false,
      directory: false,
      title: i18n.t("coverArt.pickerTitle", {}, "Choose cover art"),
      filters: [
        {
          name: i18n.t("coverArt.imageFilter", {}, "Image files"),
          extensions,
        },
      ],
    });
    if (typeof picked === "string") await this.set(target, picked);
  }

  /** Restores the automatic art. A target without custom art is left as it is. */
  async reset(target: CoverTarget): Promise<void> {
    try {
      await invoke("clear_custom_cover_art", { target });
    } catch (err) {
      toastStore.show(
        i18n.t(
          "coverArt.resetFailed",
          { error: String(err) },
          `Couldn't reset the cover art: ${err}`,
        ),
        "error",
      );
    }
  }
}

export const customCoversStore = new CustomCoversStore();
