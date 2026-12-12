import type { AlbumItem } from "../types";
import type { LabelledCoverTarget } from "../types/coverTarget";

/** An album card's drop target, or none for an album the backend gave no `album_key`. */
export function albumCoverTarget(
  album: Pick<AlbumItem, "album" | "album_key">,
): LabelledCoverTarget | undefined {
  return album.album_key
    ? { target: { kind: "album", album_key: album.album_key }, label: album.album ?? "" }
    : undefined;
}

export function artistCoverTarget(
  name: string | null | undefined,
): LabelledCoverTarget | undefined {
  return name ? { target: { kind: "artist", key: name }, label: name } : undefined;
}

export function playlistCoverTarget(id: number, name: string): LabelledCoverTarget {
  return { target: { kind: "playlist", id }, label: name };
}

export function radioStationCoverTarget(uuid: string, name: string): LabelledCoverTarget {
  return { target: { kind: "radio_station", uuid }, label: name };
}
