import type { MixKind, MixSummary } from "../types";
import { i18n } from "../stores/i18n.svelte";
import type { PlaylistCardThemeKind } from "./playlistCardTheme";

/** Maps each computed mix kind to a distinct playlist card theme so Moment mix,
 * On Repeat, Rewind, and Daily Mixes each have their own colour and icon. */
export function getMixThemeKind(kind: MixKind): PlaylistCardThemeKind {
  switch (kind.type) {
    case "on_repeat":
      return "most_played";
    case "rewind":
      return "history";
    case "daily":
      return "smart";
  }
}

/** Derives the localized display title for a computed mix. */
export function getMixTitle(kind: MixKind): string {
  switch (kind.type) {
    case "daily":
      return i18n.t("home.dailyMixName", { number: kind.number });
    case "on_repeat":
      return i18n.t("home.onRepeatTitle");
    case "rewind":
      return i18n.t("home.rewindTitle");
  }
}

/** Derives the localized subtitle for a computed mix. */
export function getMixSubtitle(mix: MixSummary): string {
  switch (mix.kind.type) {
    case "daily":
      return mix.seedArtists.join(", ");
    case "on_repeat":
      return i18n.t("home.onRepeatSubtitle");
    case "rewind":
      return i18n.t("home.rewindSubtitle");
  }
}
