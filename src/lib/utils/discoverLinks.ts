import type { DiscoverRecommendation } from "../types";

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
