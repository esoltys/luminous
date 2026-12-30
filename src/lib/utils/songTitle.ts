import { i18n } from "../stores/i18n.svelte";
import { fileName } from "./pathUtils";

/** The parts of a song its title is derived from. */
export type TitledSong = { title?: string | null; path?: string | null };

/**
 * The title tag, or for an untitled file on disk its filename without the
 * extension; `""` when there is neither. A `path` with a URI scheme (a stream
 * or a remote item) has no filename worth showing. The backend's
 * `Song::title_or_file_name` follows the same rule.
 */
export function songTitleOrFileName(song: TitledSong): string {
  const title = song.title?.trim();
  if (title) return title;
  if (!song.path || song.path.includes("://")) return "";
  const name = fileName(song.path);
  return name.replace(/(?<=.)\.[^.]*$/, "");
}

/**
 * What the UI calls a song: {@link songTitleOrFileName}, else "Unknown song".
 * With no song to hand, just the latter.
 */
export function songDisplayTitle(song: TitledSong = {}): string {
  return songTitleOrFileName(song) || i18n.t("collection.unknownSong", {}, "Unknown song");
}

/** Title sort key: the `titlesort` tag, else the title as shown. */
export function songSortTitle(song: TitledSong & { titlesort?: string | null }): string | null {
  return song.titlesort?.trim() || songTitleOrFileName(song) || null;
}
