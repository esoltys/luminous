import { i18n } from "../../stores/i18n.svelte";
import type { FileSource } from "../../types";

/** The locale string that names each kind of source. A new kind won't compile until it has one. */
const KIND_LABEL_KEYS: Record<FileSource["kind"], string> = {
  folder: "files.kind.folder",
  subsonic: "files.kind.subsonic",
  webdav: "files.kind.webdav",
  onedrive: "files.kind.onedrive",
  device: "files.kind.device",
};

/** What kind of source this is, in words: "Music folder", "WebDAV server", "OneDrive". */
export function sourceKindLabel(kind: FileSource["kind"]): string {
  return i18n.t(KIND_LABEL_KEYS[kind]);
}

/** The keys behind every label, so a test can check that each one has text. */
export const SOURCE_KIND_LABEL_KEYS: readonly string[] = Object.values(KIND_LABEL_KEYS);
