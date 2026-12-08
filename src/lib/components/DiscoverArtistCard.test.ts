import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import DiscoverArtistCard from "./DiscoverArtistCard.svelte";
import type { DiscoverRecommendation } from "../types";
import { openExternalUrl } from "../utils/openExternalUrl";

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: vi.fn(),
}));

function makeItem(overrides: Partial<DiscoverRecommendation> = {}): DiscoverRecommendation {
  return {
    artist_key: "cocteau twins",
    artist_name: "Cocteau Twins",
    musicbrainz_artist_id: "mbid-cocteau",
    score: 120,
    reasons: [
      { artist_name: "Slowdive", weight: 1.5 },
      { artist_name: "Beach House", weight: 1.3 },
    ],
    matched_tags: ["shoegaze", "dream pop"],
    feedback: null,
    first_seen_at: 1_700_000_000,
    ...overrides,
  };
}

describe("DiscoverArtistCard.svelte", () => {
  it("renders artist name, reason, and ListenBrainz link without MusicBrainz", () => {
    const onFeedback = vi.fn();
    render(DiscoverArtistCard, { props: { item: makeItem(), onFeedback } });

    expect(screen.getByText("Cocteau Twins")).toBeInTheDocument();
    expect(screen.getByText("Because you like Slowdive and Beach House")).toBeInTheDocument();
    expect(screen.queryByText("MusicBrainz")).not.toBeInTheDocument();
    expect(screen.getByText("ListenBrainz")).toBeInTheDocument();
  });

  it("renders Official link first alongside ListenBrainz when official_url is present", () => {
    const onFeedback = vi.fn();
    render(DiscoverArtistCard, {
      props: { item: makeItem({ official_url: "https://cocteautwins.com" }), onFeedback },
    });

    expect(screen.getByText("Official")).toBeInTheDocument();
    expect(screen.getByText("ListenBrainz")).toBeInTheDocument();
    expect(screen.queryByText("MusicBrainz")).not.toBeInTheDocument();
  });

  it("uses Official or ListenBrainz link in rows mode", () => {
    const onFeedback = vi.fn();
    const { rerender } = render(DiscoverArtistCard, {
      props: { item: makeItem(), mode: "rows", onFeedback },
    });

    expect(screen.getByLabelText("Open on ListenBrainz")).toBeInTheDocument();

    rerender({
      item: makeItem({ official_url: "https://cocteautwins.com" }),
      mode: "rows",
      onFeedback,
    });
    expect(screen.getByLabelText("Official")).toBeInTheDocument();
  });

  it("dispatches feedback toggles and not_interested", async () => {
    const onFeedback = vi.fn();
    const item = makeItem();
    render(DiscoverArtistCard, { props: { item, onFeedback } });

    await fireEvent.click(screen.getByLabelText("More like this"));
    expect(onFeedback).toHaveBeenCalledWith(item, "more_like_this");

    await fireEvent.click(screen.getByLabelText("Less like this"));
    expect(onFeedback).toHaveBeenCalledWith(item, "less_like_this");

    await fireEvent.click(screen.getByLabelText("Not interested"));
    expect(onFeedback).toHaveBeenCalledWith(item, "not_interested");
  });

  it("exposes CardShell primary action opening primaryUrl in both card and row modes", async () => {
    const onFeedback = vi.fn();
    const item = makeItem({ official_url: "https://cocteautwins.com" });
    const { rerender } = render(DiscoverArtistCard, { props: { item, onFeedback } });

    await fireEvent.click(screen.getByRole("button", { name: "Cocteau Twins" }));
    expect(openExternalUrl).toHaveBeenCalledWith("https://cocteautwins.com");

    vi.mocked(openExternalUrl).mockClear();
    rerender({ item: makeItem(), mode: "rows", onFeedback });
    await fireEvent.click(screen.getByRole("button", { name: "Cocteau Twins" }));
    expect(openExternalUrl).toHaveBeenCalledWith("https://listenbrainz.org/artist/mbid-cocteau/");
  });
});
