import { invoke } from "@tauri-apps/api/core";
import { announceCoverRepair } from "$lib/utils/coverRepairNotice";
import { formatCommandError } from "../utils/frontendError";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { MusicDirectory } from "../types";

/** A OneDrive folder the user picked as a music source. */
export interface OneDriveMusicFolder {
  id: number;
  driveId: string;
  itemId: string;
  name: string;
  /** Display path inside the drive, e.g. `/Music/Rock`. */
  path: string;
  /** The user's own name for it, shown instead of `name`. */
  nickname: string | null;
  /** Badge icon and colour, like a watched folder's. */
  icon: string | null;
  color: string | null;
  /** When its drive last finished a scan (Unix seconds), if ever. */
  lastSyncedAt: number | null;
  /** Songs currently available from this folder. */
  songCount: number;
}

/** A folder listed in the picker. */
export interface OneDriveBrowseFolder {
  id: string;
  name: string;
  childCount: number;
}

/** Progress of a scan; `done` marks its last event. */
interface OneDriveMusicProgress {
  toRead: number;
  read: number;
  added: number;
  updated: number;
  removed: number;
  errors: number;
  done: boolean;
  coverRepair?: boolean;
  /** Terminal failure message when the scan aborted with an error. */
  error?: string;
}

/** The permission the music source needs, asked for when the first folder is added. */
const FILES_READ_SCOPE = "Files.Read";

/**
 * The OneDrive music source (#2824): picked folders, scan progress and the folder picker. The
 * backend owns scanning and streaming; this mirrors its state through events and never assumes a
 * result after a command.
 */
class OneDriveMusicStore {
  folders = $state<OneDriveMusicFolder[]>([]);
  progress = $state<OneDriveMusicProgress | null>(null);
  syncing = $state(false);
  /** Files the last finished scan couldn't read; 0 until one finishes. */
  unreadableFiles = $state(0);
  error = $state<string | null>(null);
  pickerOpen = $state(false);
  /** The picked folder id of each OneDrive file, by drive item id, to badge songs with their folder. */
  itemFolders = $state<Record<string, number>>({});

  private initialized = false;
  private unlisten: UnlistenFn[] = [];

  async init(): Promise<void> {
    if (!this.initialized) {
      this.initialized = true;
      try {
        this.unlisten.push(
          await listen("onedrive-music-folders-changed", () => void this.load()),
          await listen("library-changed", () => void this.loadItemFolders()),
          await listen<OneDriveMusicProgress>("onedrive-music-sync-progress", (event) => {
            this.handleProgress(event.payload);
          }),
        );
      } catch {
        // Event listeners are unavailable outside Tauri (tests).
      }
    }
    await this.load();
    try {
      this.syncing = (await invoke<boolean | null>("onedrive_music_syncing")) ?? false;
    } catch {
      // Optional in tests
    }
  }

  /** Applies one `onedrive-music-sync-progress` event from the backend lifecycle stream. */
  handleProgress(payload: OneDriveMusicProgress): void {
    if (payload.coverRepair) announceCoverRepair("OneDrive");
    this.syncing = !payload.done;
    this.progress = payload.done ? null : payload;
    if (payload.done) {
      // Overwrite even on aborted scans (errors: 0) so a stale read-error banner doesn't linger beside a fatal error.
      this.unreadableFiles = payload.errors;
      this.error = payload.error ?? null;
      void this.loadItemFolders();
    } else {
      this.error = null;
    }
  }

  async load(): Promise<void> {
    try {
      this.folders = (await invoke<OneDriveMusicFolder[] | null>("onedrive_music_folders")) ?? [];
    } catch (e) {
      console.error("Failed to load OneDrive music folders:", e);
    }
    await this.loadItemFolders();
  }

  private async loadItemFolders(): Promise<void> {
    try {
      this.itemFolders =
        (await invoke<Record<string, number> | null>("onedrive_item_folders")) ?? {};
    } catch {
      // Optional in tests
    }
  }

  /** The picked folder a `onedrive://{drive}/{item}` song location is in. */
  folderOf(path: string | null | undefined): OneDriveMusicFolder | undefined {
    const item = path?.match(/^onedrive:\/\/[^/]+\/(.+)$/i)?.[1];
    const id = item === undefined ? undefined : this.itemFolders[item];
    return id === undefined ? undefined : this.folders.find((f) => f.id === id);
  }

  /** What to call the folder: the user's nickname, else its OneDrive name. */
  displayName(folder: OneDriveMusicFolder): string {
    return folder.nickname?.trim() || folder.name;
  }

  /** Portable `driveId/itemId` key used in synced smart-playlist rules. */
  folderKey(folder: Pick<OneDriveMusicFolder, "driveId" | "itemId">): string {
    return `${folder.driveId}/${folder.itemId}`;
  }

  /**
   * The folder as a library badge shows it. The negative id keeps it clear of
   * watched directories (positive) and the WebDAV and Subsonic servers (see
   * `collectionStore.getDirectoryForPath`); nothing acts on it beyond display.
   */
  badgeOf(folder: OneDriveMusicFolder): MusicDirectory {
    return {
      id: -2_000_000 - folder.id,
      path: folder.path,
      nickname: this.displayName(folder),
      icon: folder.icon || "cloud",
      color: folder.color,
      is_available: true,
    };
  }

  async updateAppearance(
    folder: OneDriveMusicFolder,
    appearance: { nickname: string | null; icon: string | null; color: string | null },
  ): Promise<void> {
    await invoke("onedrive_update_music_folder", { id: folder.id, ...appearance });
    await this.load();
  }

  /** The folders inside `folderId` of the user's drive, or its top level. */
  browse(folderId: string | null): Promise<OneDriveBrowseFolder[]> {
    return invoke<OneDriveBrowseFolder[]>("onedrive_browse_folders", { folderId });
  }

  /** Asks Microsoft for read access to the user's files if it hasn't been granted. */
  async ensureAccess(): Promise<void> {
    await invoke("onedrive_ensure_scope", { scope: FILES_READ_SCOPE });
  }

  async add(item: OneDriveBrowseFolder, path: string): Promise<boolean> {
    this.error = null;
    try {
      await invoke("onedrive_add_music_folder", { itemId: item.id, name: item.name, path });
      return true;
    } catch (e) {
      this.error = formatCommandError(e);
      return false;
    }
  }

  async remove(folder: OneDriveMusicFolder): Promise<void> {
    this.error = null;
    try {
      await invoke("onedrive_remove_music_folder", { id: folder.id });
    } catch (e) {
      this.error = formatCommandError(e);
    }
  }

  async syncNow(): Promise<void> {
    if (this.syncing) return;
    this.error = null;
    this.syncing = true;
    try {
      await invoke("onedrive_sync_music");
    } catch (e) {
      this.error = formatCommandError(e);
    } finally {
      this.syncing = false;
      this.progress = null;
    }
  }

  openPicker() {
    this.pickerOpen = true;
  }

  closePicker() {
    this.pickerOpen = false;
  }
}

export const onedriveMusicStore = new OneDriveMusicStore();
