import type { DiscoverRecommendation } from "../types";

/** MusicBrainz artist page URL when MBID is known, otherwise an artist search URL. */
export function musicbrainzArtistUrl(
  item: Pick<DiscoverRecommendation, "artist_name" | "musicbrainz_artist_id">,
): string {
  return item.musicbrainz_artist_id
    ? `https://musicbrainz.org/artist/${item.musicbrainz_artist_id}`
    : `https://musicbrainz.org/search?query=${encodeURIComponent(item.artist_name)}&type=artist`;
}

/** ListenBrainz artist page URL when MBID is known, otherwise `null`. */
export function listenbrainzArtistUrl(
  item: Pick<DiscoverRecommendation, "musicbrainz_artist_id">,
): string | null {
  return item.musicbrainz_artist_id
    ? `https://listenbrainz.org/artist/${item.musicbrainz_artist_id}/`
    : null;
}
