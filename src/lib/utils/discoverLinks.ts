import type { DiscoverRecommendation } from "../types";
import { i18n } from "../stores/i18n.svelte";

/** ListenBrainz artist page URL when MBID is known, otherwise an artist search URL. */
export function listenbrainzArtistUrl(
  item: Pick<DiscoverRecommendation, "artist_name" | "musicbrainz_artist_id">,
): string {
  return item.musicbrainz_artist_id
    ? `https://listenbrainz.org/artist/${item.musicbrainz_artist_id}/`
    : `https://listenbrainz.org/search/?search_term=${encodeURIComponent(item.artist_name)}&search_type=artist`;
}

/** Primary external link for a Discover artist: official homepage when known, otherwise ListenBrainz. */
export function discoverArtistPrimaryUrl(
  item: Pick<DiscoverRecommendation, "artist_name" | "musicbrainz_artist_id" | "official_url">,
): string {
  return item.official_url || listenbrainzArtistUrl(item);
}

/** Accessible label/title for a Discover artist's primary external link. */
export function discoverArtistPrimaryTitle(
  item: Pick<DiscoverRecommendation, "official_url">,
): string {
  return item.official_url
    ? i18n.t("discover.officialLink", {}, "Official")
    : i18n.t("discover.openListenBrainz", {}, "Open on ListenBrainz");
}

/** Comma-separated seed artist names behind a Discover recommendation (no prefix). */
export function discoverArtistSeedNames(item: Pick<DiscoverRecommendation, "reasons">): string {
  return item.reasons
    .map((r) => r.artist_name)
    .filter(Boolean)
    .join(", ");
}

/** Human-readable "Because you like ..." summary for a Discover recommendation. */
export function discoverArtistReasonText(item: Pick<DiscoverRecommendation, "reasons">): string {
  const names = item.reasons.map((r) => r.artist_name).filter(Boolean);
  if (names.length === 0) return "";
  if (names.length === 1) {
    return i18n.t("discover.becauseOne", { artist: names[0] }, `Because you like ${names[0]}`);
  }
  const last = names[names.length - 1];
  const rest = names.slice(0, -1).join(", ");
  return i18n.t(
    "discover.becauseMany",
    { artists: rest, last },
    `Because you like ${rest} and ${last}`,
  );
}
