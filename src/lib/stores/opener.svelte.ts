import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import type { StationListFile, SupportedExtensions } from "../types";
import { createEventScope } from "../utils/eventScope";
import { i18n } from "./i18n.svelte";
import { playerStore } from "./player.svelte";
import { playlistsStore } from "./playlists.svelte";
import { toastStore } from "./toast.svelte";
import { customCoversStore, DEFAULT_IMAGE_EXTENSIONS } from "./customCovers.svelte";
import { coverDropTargetAt, highlightCoverDropTarget } from "../utils/coverDropTarget";
import type { LabelledCoverTarget } from "../types/coverTarget";

/** An image dropped on a card that the user has yet to confirm as its cover. */
export interface PendingCoverDrop {
  drop: LabelledCoverTarget;
  path: string;
  /** Whether the target already has custom art, which the drop would replace. */
  hasCustom: boolean;
}

/**
 * Owns every "open external paths" workflow: file/folder dialogs, drag-and-drop
 * handling, OS file-association / CLI startup files, `open-file-request` events,
 * and station-list import offers (#2326).
 */
export class OpenerStore {
  /** Station-list playlist files the user just opened or dropped, waiting
   * for them to confirm the import; `StationListImportDialog` shows while
   * this is non-empty (#2279). */
  pendingStationLists = $state<StationListFile[]>([]);
  /** Whether an OS file/folder drag is currently hovering the window. */
  isDragActive = $state(false);
  /** Whether Shift is held during an active drag (append vs. replace Queue). */
  isShiftHeld = $state(false);

  private events = createEventScope(import.meta.hot);
  private extensionsPromise: Promise<SupportedExtensions> | null = null;
  private shiftPollInterval: ReturnType<typeof setInterval> | undefined;

  constructor() {
    void this.init();
  }

  private async init() {
    try {
      // A file association (or `luminous <file>`) launched a second instance
      // while this one was already running; the backend forwards the paths
      // here instead of spawning a separate window.
      await this.events.listen<string[]>("open-file-request", (event) => {
        void this.openAndPlay(event.payload);
      });

      const startupFile = await invoke<string | null>("get_startup_file");
      if (startupFile) {
        await this.openAndPlay([startupFile]);
      }
    } catch (err) {
      console.error("Failed to initialize OpenerStore:", err);
    }
  }

  /** Fetches the backend's authoritative audio and playlist extension lists
   * once and caches them for subsequent file-open dialogs. */
  getSupportedExtensions(): Promise<SupportedExtensions> {
    if (!this.extensionsPromise) {
      this.extensionsPromise = invoke<SupportedExtensions>("get_supported_extensions").catch(
        (err) => {
          this.extensionsPromise = null;
          throw err;
        },
      );
    }
    return this.extensionsPromise;
  }

  /** An image dropped on a card, waiting for the user to confirm it is the new cover (#2748).
   * `CoverDropConfirmModal` shows while this is set; nothing is written until `confirmCoverDrop`. */
  pendingCoverDrop = $state<PendingCoverDrop | null>(null);
  private imageExtensions: string[] = DEFAULT_IMAGE_EXTENSIONS;
  private imageDragActive = false;

  /** Whether every dropped path is an image, so the drop is cover art, not music. */
  private isImageDrop(paths: string[]): boolean {
    return (
      paths.length > 0 &&
      paths.every((p) => this.imageExtensions.includes(p.split(".").pop()?.toLowerCase() ?? ""))
    );
  }

  /** The card under an OS drag position (physical pixels), highlighted as a side effect. */
  private coverDropAt(position: { x: number; y: number }) {
    const ratio = window.devicePixelRatio || 1;
    const hit = coverDropTargetAt(position.x / ratio, position.y / ratio);
    highlightCoverDropTarget(hit?.element ?? null);
    return hit;
  }

  private async stageCoverDrop(drop: LabelledCoverTarget, path: string) {
    const hasCustom =
      (await customCoversStore.currentFilename(drop.target).catch(() => null)) !== null;
    this.pendingCoverDrop = { drop, path, hasCustom };
  }

  /** Applies the staged cover drop, the user having confirmed it. */
  async confirmCoverDrop() {
    const pending = this.pendingCoverDrop;
    this.pendingCoverDrop = null;
    if (pending) await customCoversStore.set(pending.drop.target, pending.path);
  }

  /** Discards the staged cover drop; nothing was written. */
  cancelCoverDrop() {
    this.pendingCoverDrop = null;
  }

  /** Holds station-list files from an open/drop outcome for the import
   * confirmation, and reports whether there were any. */
  private offerStationLists(lists: StationListFile[] | undefined): boolean {
    if (!lists?.length) return false;
    this.pendingStationLists = lists;
    return true;
  }

  /** Takes the station lists awaiting confirmation, clearing the offer —
   * called by the dialog's Import (to import them) and Cancel (to drop them). */
  takePendingStationLists(): StationListFile[] {
    const lists = this.pendingStationLists;
    this.pendingStationLists = [];
    return lists;
  }

  /** Handles the shared post-IPC outcome for `openAndPlay` and `addPathsToQueue`:
   * offers any station lists, shows empty/skipped toasts, and refreshes playlists.
   * Returns true when at least one track was opened or added. */
  private async applyOpenOutcome(
    count: number,
    skipped: number,
    stationLists: StationListFile[],
    emptyToast: string,
  ): Promise<boolean> {
    const offeredStations = this.offerStationLists(stationLists);
    if (count === 0) {
      if (!offeredStations) {
        toastStore.show(emptyToast, "error");
      }
      return false;
    }
    if (skipped > 0) {
      toastStore.show(i18n.plural("playerBar.tracksSkippedToast", skipped), "error");
    }
    await playlistsStore.refreshPlaylists();
    return true;
  }

  async openAndPlay(paths: string[]) {
    playerStore.completedSession = null;
    const outcome = await invoke<{
      played: number;
      skipped: number;
      station_lists: StationListFile[];
    }>("open_and_play", { paths });
    const hasPlayed = await this.applyOpenOutcome(
      outcome.played,
      outcome.skipped,
      outcome.station_lists,
      i18n.t("playerBar.openNothingPlayable", {}, "No supported audio files found to play."),
    );
    if (!hasPlayed) return outcome;
    const queuePl = await playlistsStore.requireQueue();
    playerStore.activeContextName = i18n.t("playerBar.queueTitle");
    await playlistsStore.selectPlaylist(queuePl.id);
    return outcome;
  }

  /** Drag-and-dropped (or otherwise opened) paths, appended to the end of the
   * Queue instead of replacing it — the "hold Shift to append" counterpart to
   * `openAndPlay`. Playback is left untouched. */
  async addPathsToQueue(paths: string[]) {
    playerStore.completedSession = null;
    const outcome = await invoke<{
      added: number;
      skipped: number;
      station_lists: StationListFile[];
    }>("add_paths_to_queue", { paths });
    const hasAdded = await this.applyOpenOutcome(
      outcome.added,
      outcome.skipped,
      outcome.station_lists,
      i18n.t("dragDrop.nothingToAdd", {}, "No supported audio files found to add."),
    );
    if (!hasAdded) return outcome;
    const qPl = playlistsStore.queuePlaylist;
    if (qPl && playlistsStore.activePlaylistId === qPl.id) {
      await playlistsStore.selectPlaylist(qPl.id);
    }
    return outcome;
  }

  /** Runs a picker and plays what was chosen. False when nothing was chosen
   * or nothing chosen could be opened. */
  private async pickAndOpen(
    options: Parameters<typeof open>[0],
    errorContext: string,
  ): Promise<boolean> {
    try {
      const selected = await open(options);
      if (selected) {
        const paths = Array.isArray(selected) ? selected : [selected];
        if (paths.length > 0) {
          const outcome = await this.openAndPlay(paths);
          return outcome.played > 0 || (outcome.station_lists?.length ?? 0) > 0;
        }
      }
    } catch (err) {
      console.error(`Failed to open ${errorContext}:`, err);
    }
    return false;
  }

  async openFileDialog(): Promise<boolean> {
    try {
      const { audio, playlists } = await this.getSupportedExtensions();
      return await this.pickAndOpen(
        {
          multiple: true,
          directory: false,
          title: i18n.t("topNav.openFilesTitle", {}, "Open audio files or playlists"),
          filters: [
            {
              name: i18n.t("topNav.fileFilterSupported"),
              extensions: [...audio, ...playlists],
            },
            {
              name: i18n.t("topNav.fileFilterAudio"),
              extensions: [...audio],
            },
            {
              name: i18n.t("topNav.fileFilterPlaylists"),
              extensions: [...playlists],
            },
          ],
        },
        "files/playlists",
      );
    } catch (err) {
      console.error("Failed to load supported extensions:", err);
      return false;
    }
  }

  /** Plays every audio file under the picked folder(s) (recursively) without
   * adding the folder to the watched library — the button counterpart to
   * dropping a folder on the window. */
  openFolderDialog(): Promise<boolean> {
    return this.pickAndOpen(
      {
        multiple: true,
        directory: true,
        title: i18n.t("emptyLibrary.playFolder"),
      },
      "folder",
    );
  }

  private async refreshShiftHeld() {
    try {
      this.isShiftHeld = await invoke<boolean>("is_shift_key_held");
    } catch (e) {
      console.warn("Failed to query Shift key state:", e);
    }
  }

  private stopShiftPolling() {
    if (this.shiftPollInterval) {
      clearInterval(this.shiftPollInterval);
      this.shiftPollInterval = undefined;
    }
    this.isShiftHeld = false;
  }

  private async handleFilesDropped(paths: string[]) {
    const append = await invoke<boolean>("is_shift_key_held").catch(() => false);
    if (append) {
      const outcome = await this.addPathsToQueue(paths);
      if (outcome.added > 0) {
        toastStore.show(i18n.plural("dragDrop.addedSongs", outcome.added), "success");
      }
    } else {
      const outcome = await this.openAndPlay(paths);
      if (outcome.played > 0) {
        toastStore.show(i18n.plural("dragDrop.playingSongs", outcome.played), "success");
      }
    }
  }

  /**
   * Attaches the native webview drag-and-drop listener, keeping `isDragActive`
   * and `isShiftHeld` updated while mounted. Returns a cleanup function for
   * `onMount`.
   */
  attachDragDrop(): () => void {
    let disposed = false;
    let dragDropUnlisten: (() => void) | undefined;

    void customCoversStore.loadImageExtensions().then((images) => {
      this.imageExtensions = images;
    });

    // Must be getCurrentWebview(), not getCurrentWindow(): the Rust side
    // (manager/webview.rs's emit_to_webview) emits drag-drop events scoped to
    // an EventTarget::Webview, so Window.onDragDropEvent() silently never fires.
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        // Only "enter" and "drop" carry the paths; an image drag is cover art, so it never shows
        // the play/queue overlay, and it is judged on its paths once and remembered.
        if (payload.type === "enter") this.imageDragActive = this.isImageDrop(payload.paths);

        if (payload.type === "drop") {
          this.isDragActive = false;
          this.stopShiftPolling();
          this.imageDragActive = false;
          const hit = this.isImageDrop(payload.paths) ? this.coverDropAt(payload.position) : null;
          highlightCoverDropTarget(null);
          if (hit) void this.stageCoverDrop(hit.drop, payload.paths[0]);
          else void this.handleFilesDropped(payload.paths);
        } else if (payload.type === "leave") {
          this.imageDragActive = false;
          highlightCoverDropTarget(null);
          this.isDragActive = false;
          this.stopShiftPolling();
        } else if (this.imageDragActive) {
          this.coverDropAt(payload.position);
        } else if (!this.isDragActive) {
          // An OS file drag never gives the target window keyboard focus while
          // hovering, so DOM keydown/keyup listeners cannot fire; poll physical
          // Shift state from the OS while the drag is active.
          this.isDragActive = true;
          void this.refreshShiftHeld();
          this.shiftPollInterval = setInterval(() => void this.refreshShiftHeld(), 150);
        }
      })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          dragDropUnlisten = unlisten;
        }
      })
      .catch((e) => {
        console.warn("Failed to attach drag-and-drop listener:", e);
      });

    return () => {
      disposed = true;
      this.isDragActive = false;
      this.isShiftHeld = false;
      this.stopShiftPolling();
      dragDropUnlisten?.();
    };
  }

  /** Stops listening to backend events and clears any active drag polling. */
  dispose() {
    this.events.dispose();
    this.stopShiftPolling();
  }
}

export const openerStore = new OpenerStore();
