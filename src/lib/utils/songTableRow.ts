import type { SongTableRow } from "../components/SongTable.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { i18n } from "../stores/i18n.svelte";
import type { Song } from "../types";

/** How `SongTable` shows a library song: greyed out when its file can't be played now. */
export function libraryRow(song: Song): SongTableRow {
  const disconnected = !song.unavailable && collectionStore.isPathOnDisconnectedDrive(song.path);
  return {
    key: String(song.id),
    song,
    disabled: song.unavailable || disconnected,
    disabledTooltip: disconnected ? i18n.t("collection.driveDisconnectedTooltip") : undefined,
  };
}
