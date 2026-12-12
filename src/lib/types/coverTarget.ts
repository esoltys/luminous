/**
 * What a custom cover belongs to (#2748). Mirrors `custom_cover::CoverTarget` in the backend.
 * `album_key` is the album item's own `album_key`; never recompute it in the frontend.
 */
export type CoverTarget =
  | { kind: "album"; album_key: string }
  | { kind: "artist"; key: string }
  | { kind: "playlist"; id: number }
  | { kind: "radio_station"; uuid: string };

/** A cover target plus the name shown when asking the user to confirm a change. */
export interface LabelledCoverTarget {
  target: CoverTarget;
  label: string;
}

/** The `custom_covers` lookup key of a non-album target, matching the backend's `(kind, key)`. */
export function customCoverKey(target: CoverTarget): string | null {
  switch (target.kind) {
    case "artist":
      return `artist:${target.key.toLowerCase()}`;
    case "playlist":
      return `playlist:${target.id}`;
    case "radio_station":
      return `radio_station:${target.uuid.toLowerCase()}`;
    case "album":
      return null;
  }
}
