import { resolveDisplayPath } from "../../stores/displayPath.svelte";
import { invoke } from "@tauri-apps/api/core";
import { playerStore } from "../../stores/player.svelte";
import { playlistsStore } from "../../stores/playlists.svelte";
import { navigationStore } from "../../stores/navigation.svelte";
import { devicesStore } from "../../stores/devices.svelte";
import { toastStore } from "../../stores/toast.svelte";
import { i18n } from "../../stores/i18n.svelte";
import { deviceName } from "../../utils/devices";
import type { ConnectedDevice, FileEntry, FileSource, Song } from "../../types";

/**
 * What the Files view does to a folder of a source, or a file in one
 * (#1841, #1884, #1885): the header buttons act on the open folder, the
 * menus on a child folder or file, all through here. A folder is
 * `(source, path)`, names from the source's root; `name` is what toasts and
 * the queue's context call it. Every action reports its own outcome in a
 * toast and never throws.
 */

/** The library songs in a folder and below it, in layout order. */
function songsIn(source: FileSource, path: string[]): Promise<Song[]> {
  return invoke<Song[]>("get_source_songs", { source, path });
}

/** Plays a folder's songs, from `startSongId` when given (else the first). */
export async function playFolder(
  source: FileSource,
  path: string[],
  name: string,
  startSongId?: number,
) {
  try {
    const songs = await songsIn(source, path);
    // A song the folder query didn't return (it can lag a rescan) still plays, alone.
    const ids =
      songs.length > 0 ? songs.map((s) => s.id) : startSongId !== undefined ? [startSongId] : [];
    if (ids.length === 0) {
      toastStore.show(i18n.t("files.nothingToPlay"), "info");
      return;
    }
    const start = startSongId === undefined ? 0 : Math.max(0, ids.indexOf(startSongId));
    await playerStore.playSongs(ids, start, undefined, undefined, name);
  } catch (err) {
    console.error("Failed to play folder:", err);
    toastStore.show(i18n.t("files.playFailed"), "error");
  }
}

export async function queueFolder(source: FileSource, path: string[], name: string) {
  try {
    const songs = await songsIn(source, path);
    if (songs.length === 0) {
      toastStore.show(i18n.t("files.nothingToPlay"), "info");
      return;
    }
    await playlistsStore.addSongsToQueue(songs.map((s) => s.id));
    toastStore.show(i18n.t("playlists.addedToQueueSuccess", { name }));
  } catch (err) {
    console.error("Failed to queue folder:", err);
    toastStore.show(i18n.t("files.queueFailed"), "error");
  }
}

/**
 * A new smart playlist named after the folder that follows its contents, then
 * opened. For local, WebDAV and OneDrive folders (see `hasFolderRule`).
 */
export async function smartPlaylistFromFolder(source: FileSource, path: string[], name: string) {
  try {
    const rule = await invoke<string>("get_source_folder_rule", { source, path });
    const playlist = await playlistsStore.createPlaylist(name);
    await playlistsStore.updatePlaylistSpec(playlist.id, rule);
    navigationStore.viewPlaylist(playlist.id);
  } catch (err) {
    console.error("Failed to create a smart playlist from a folder:", err);
    toastStore.show(i18n.t("files.playlistFailed"), "error");
  }
}

/** Which sources' folders a rule can name. A record so that a new source kind
 * must answer; the backend's `folder_rule` refuses the same ones. */
const FOLDER_RULE_SOURCES: Record<FileSource["kind"], boolean> = {
  folder: true,
  webdav: true,
  onedrive: true,
  subsonic: false,
  device: false,
};

export function hasFolderRule(source: FileSource): boolean {
  return FOLDER_RULE_SOURCES[source.kind];
}

/** A new custom playlist named after the folder, holding its songs: for
 * sources whose folders no rule can name. */
export async function playlistFromFolder(source: FileSource, path: string[], name: string) {
  try {
    const songs = await songsIn(source, path);
    if (songs.length === 0) {
      toastStore.show(i18n.t("files.nothingToPlay"), "info");
      return;
    }
    const playlist = await playlistsStore.createPlaylist(name);
    await playlistsStore.addSongsToPlaylist(
      playlist.id,
      songs.map((s) => s.id),
    );
    toastStore.show(i18n.t("playlists.addedToPlaylistSuccess", { name: playlist.name }));
  } catch (err) {
    console.error("Failed to create a playlist from a folder:", err);
    toastStore.show(i18n.t("files.playlistFailed"), "error");
  }
}

/** Looks for new and changed files in the folder; only folder sources scan. */
export async function scanFolder(source: FileSource, path: string[]) {
  try {
    await invoke("scan_source_folder", { source, path });
  } catch (err) {
    console.error("Failed to scan folder:", err);
    toastStore.show(i18n.t("files.scanFailed"), "error");
  }
}

/** Adds the folder at `location`, a local path, to a device's sync selection. */
export async function addFolderToDeviceSync(
  device: ConnectedDevice,
  location: string,
  name: string,
) {
  const deviceLabel = deviceName(device);
  try {
    if (!(await devicesStore.addFolderToSync(device.id, location))) {
      toastStore.show(
        i18n.t("files.alreadySyncing", { folder: name, device: deviceLabel }),
        "info",
      );
      return;
    }
    toastStore.show(i18n.t("files.addedToSync", { folder: name, device: deviceLabel }), "success");
  } catch (err) {
    console.error("Failed to add folder to device sync:", err);
    toastStore.show(i18n.t("files.addToSyncFailed", { device: deviceLabel }), "error");
  }
}

/** Opens `entry`, a file in the folder `path` whose `opensInApp` is set, in
 * the app its type opens with. When there is none the backend shows it in
 * the file manager instead, and a toast says why. */
export async function openFile(source: FileSource, path: string[], entry: FileEntry) {
  try {
    const outcome = await invoke<"opened" | "revealed">("open_source_file", {
      source,
      path: [...path, entry.name],
    });
    if (outcome === "revealed") {
      toastStore.show(
        i18n.t("files.noAppToOpen", { type: `.${(entry.fileType ?? "").toLowerCase()}` }),
        "info",
      );
    }
  } catch (err) {
    console.error("Failed to open a file:", err);
    toastStore.show(i18n.t("files.openFailed"), "error");
  }
}

/** Copies local paths to the clipboard, one per line. */
export async function copyPaths(locations: string[]) {
  try {
    const shown = await Promise.all(locations.map(resolveDisplayPath));
    await navigator.clipboard.writeText(shown.join("\n"));
    toastStore.show(i18n.plural("files.pathsCopied", locations.length), "success", 3000);
  } catch (err) {
    console.error("Failed to copy paths:", err);
    toastStore.show(i18n.t("files.copyFailed"), "error");
  }
}
