import { describe, it, expect } from "vitest";
import { discoverArtistPrimaryUrl, listenbrainzArtistUrl } from "./discoverLinks";

describe("discoverLinks", () => {
  it("returns direct ListenBrainz artist URL when MBID is known", () => {
    expect(
      listenbrainzArtistUrl({
        artist_name: "Ariana Grande",
        musicbrainz_artist_id: "f4fdbb4c-e4b1-47a0-b83b-d339bbf44723",
      }),
    ).toBe("https://listenbrainz.org/artist/f4fdbb4c-e4b1-47a0-b83b-d339bbf44723/");
  });

  it("falls back to ListenBrainz artist search URL when MBID is missing", () => {
    expect(
      listenbrainzArtistUrl({
        artist_name: "Ariana Grande",
        musicbrainz_artist_id: null,
      }),
    ).toBe("https://listenbrainz.org/search/?search_term=Ariana%20Grande&search_type=artist");
  });

  it("prefers official_url over ListenBrainz when present", () => {
    expect(
      discoverArtistPrimaryUrl({
        artist_name: "Ariana Grande",
        musicbrainz_artist_id: "f4fdbb4c-e4b1-47a0-b83b-d339bbf44723",
        official_url: "https://www.arianagrande.com/",
      }),
    ).toBe("https://www.arianagrande.com/");
  });

  it("falls back to ListenBrainz when official_url is absent", () => {
    expect(
      discoverArtistPrimaryUrl({
        artist_name: "Ariana Grande",
        musicbrainz_artist_id: "f4fdbb4c-e4b1-47a0-b83b-d339bbf44723",
        official_url: null,
      }),
    ).toBe("https://listenbrainz.org/artist/f4fdbb4c-e4b1-47a0-b83b-d339bbf44723/");
  });
});
