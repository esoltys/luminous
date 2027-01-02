import { BANDCAMP_ALBUM_URL, REDBUBBLE_SHOP_URL } from "../utils/supportLinks";

type SupportExtraPlatform = "bandcamp" | "redbubble";

/**
 * Cross-platform creator music and merch shown in Supporting Luminous (#3439).
 * Adding a new entry with a fresh `id` displays its card on Windows and Linux
 * and lights up the app-icon notification dot once until viewed.
 */
export interface SupportExtraEntry {
  /** Stable identifier persisted in `supporter_content_seen`. */
  id: string;
  platform: SupportExtraPlatform;
  /** Locale key for the short category badge (e.g. "Music", "Merch"). */
  categoryKey: string;
  /** Display title of the album or product. */
  title: string;
  /** Locale key that words the card heading around `{title}`, e.g. to name the product. */
  titleKey?: string;
  /** Locale key for the short description under the title. */
  descriptionKey: string;
  /** Locale key for the action button label. */
  actionKey: string;
  /** Bundled image path under `static/`. */
  art: string;
  /** True when the image has a light backdrop and benefits from a light rounded frame. */
  lightBackdrop?: boolean;
  /** External URL opened in the user's browser. */
  url: string;
}

export const SUPPORT_EXTRAS: readonly SupportExtraEntry[] = [
  {
    id: "bandcamp-luminous",
    platform: "bandcamp",
    categoryKey: "support.extraBandcampCategory",
    title: "Luminous",
    descriptionKey: "support.extraBandcampDescription",
    actionKey: "support.extraBandcampAction",
    art: "support/luminous-album.jpg",
    url: BANDCAMP_ALBUM_URL,
  },
  {
    id: "redbubble-lift-each-other-up",
    platform: "redbubble",
    categoryKey: "support.extraRedbubbleCategory",
    title: "Lift Each Other Up",
    titleKey: "support.extraRedbubbleTitle",
    descriptionKey: "support.extraRedbubbleDescription",
    actionKey: "support.extraRedbubbleAction",
    art: "support/lift-each-other-up-shirt.jpg",
    lightBackdrop: true,
    url: REDBUBBLE_SHOP_URL,
  },
];
