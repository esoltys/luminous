import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import AlbumRowCard from "./AlbumRowCard.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { prefs } from "../stores/prefs.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { AlbumItem } from "../types";

describe("AlbumRowCard.svelte", () => {
  const mockAlbum: AlbumItem = {
    album: "Fake Nudes",
    artist: "Barenaked Ladies",
    year: 2017,
    track_count: 14,
    disc_count: 1,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    genre: "Alternative",
    rating: -1,
    total_duration_nanosec: 0,
  };

  beforeEach(() => {
    vi.clearAllMocks();
    prefs.ratingStyle = "stars";
  });

  it("renders album title/year on top and artist/rating on bottom", () => {
    const { getByText } = render(AlbumRowCard, { props: { album: mockAlbum } });

    expect(getByText("Fake Nudes")).toBeInTheDocument();
    expect(getByText("2017")).toBeInTheDocument();
    expect(getByText("Barenaked Ladies")).toBeInTheDocument();
  });

  it("leaves the year out of the row and its label when hideYear is set", () => {
    const { queryByText, getByRole } = render(AlbumRowCard, {
      props: { album: mockAlbum, hideYear: true },
    });

    expect(queryByText("2017")).not.toBeInTheDocument();
    expect(getByRole("button", { name: /Fake Nudes/ }).getAttribute("aria-label")).not.toContain(
      "2017",
    );
  });

  it("keeps the unrated rating control inside a hover/focus `group` so it can be revealed", () => {
    const { container } = render(AlbumRowCard, { props: { album: mockAlbum } });
    const control = container.querySelector('[role="group"][aria-label="Rating"]')!;
    expect(control).toHaveClass("opacity-0");
    expect(control.closest(".group")).not.toBeNull();
  });

  it("rates the album via the rating widget without navigating to it", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(4);
    const viewAlbumSpy = vi.spyOn(navigationStore, "viewAlbum");
    const { getByLabelText } = render(AlbumRowCard, { props: { album: mockAlbum } });

    await fireEvent.click(getByLabelText("Rate 4 of 5"));

    expect(invoke).toHaveBeenCalledWith("set_album_rating", { album: "Fake Nudes", rating: 4 });
    expect(viewAlbumSpy).not.toHaveBeenCalled();
  });

  it("shows Various Artists when the album has no artist", () => {
    const { getByText } = render(AlbumRowCard, {
      props: { album: { ...mockAlbum, artist: null } },
    });
    expect(getByText("Various Artists")).toBeInTheDocument();
  });

  it("navigates to the album on click by default", async () => {
    const viewAlbumSpy = vi.spyOn(navigationStore, "viewAlbum");
    const { getByRole } = render(AlbumRowCard, { props: { album: mockAlbum } });

    await fireEvent.click(getByRole("button", { name: /^Fake Nudes/ }));

    expect(viewAlbumSpy).toHaveBeenCalledWith("Fake Nudes");
  });

  it("calls a custom click handler when passed", async () => {
    const handleClick = vi.fn();
    const { getByRole } = render(AlbumRowCard, {
      props: { album: mockAlbum, onclick: handleClick },
    });

    await fireEvent.click(getByRole("button", { name: /^Fake Nudes/ }));

    expect(handleClick).toHaveBeenCalled();
  });

  it("forwards the context menu event", async () => {
    const handleContextMenu = vi.fn();
    const { getByText } = render(AlbumRowCard, {
      props: { album: mockAlbum, oncontextmenu: handleContextMenu },
    });

    await fireEvent.contextMenu(getByText("Fake Nudes"));

    expect(handleContextMenu).toHaveBeenCalled();
  });

  it("renders favourite corner flag when album rating is 5", () => {
    const favoritedAlbum = { ...mockAlbum, rating: 5 };
    const { getByTestId } = render(AlbumRowCard, { props: { album: favoritedAlbum } });
    expect(getByTestId("favourite-corner-flag")).toBeInTheDocument();
  });

  it("does not render favourite corner flag when album rating is not 5", () => {
    const unratedAlbum = { ...mockAlbum, rating: 2 };
    const { queryByTestId } = render(AlbumRowCard, { props: { album: unratedAlbum } });
    expect(queryByTestId("favourite-corner-flag")).toBeNull();
  });

  it("renders proportional accent bar when progressPercent is provided", () => {
    const { getByTestId } = render(AlbumRowCard, {
      props: { album: mockAlbum, progressPercent: 75 },
    });
    const bar = getByTestId("stats-accent-bar");
    expect(bar).toBeInTheDocument();
    expect(bar).toHaveStyle({ width: "75%" });
  });

  it("does not render proportional accent bar when progressPercent is undefined or 0", () => {
    const { queryByTestId, rerender } = render(AlbumRowCard, {
      props: { album: mockAlbum },
    });
    expect(queryByTestId("stats-accent-bar")).toBeNull();

    rerender({ album: mockAlbum, progressPercent: 0 });
    expect(queryByTestId("stats-accent-bar")).toBeNull();
  });

  it("renders suffix with shrink-0 and ms-auto alignment", () => {
    const suffix = createRawSnippet(() => ({
      render: () => '<span data-testid="custom-suffix">Action</span>',
    }));
    const { getByTestId } = render(AlbumRowCard, {
      props: { album: mockAlbum, suffix },
    });
    const suffixEl = getByTestId("custom-suffix");
    expect(suffixEl).toBeInTheDocument();
    expect(suffixEl.parentElement).toHaveClass("shrink-0", "ms-auto");
  });

  // jsdom can't evaluate container queries, so these check which element each one is wired to.
  it("gives the artist name the whole line in a narrow row by hiding the stars (#3191)", () => {
    const { container } = render(AlbumRowCard, { props: { album: mockAlbum } });
    const stars = container.querySelector('[role="group"][aria-label="Rating"]')!;

    expect(stars.parentElement).toHaveClass("hidden", "@min-[16rem]:block");
    expect(stars.closest(".\\@container")).toHaveTextContent(mockAlbum.artist!);
  });

  it("swaps a five-star album's stars for a heart in a narrow row (#3191)", () => {
    const { container } = render(AlbumRowCard, {
      props: { album: { ...mockAlbum, rating: 5 } },
    });

    const heart = container.querySelector("button[aria-pressed]")!;
    expect(heart.closest("span.\\@min-\\[16rem\\]\\:hidden")).not.toBeNull();
  });

  it("leaves no heart behind for a rating under five stars (#3191)", () => {
    const { container } = render(AlbumRowCard, {
      props: { album: { ...mockAlbum, rating: 3 } },
    });

    expect(container.querySelector("button[aria-pressed]")).toBeNull();
  });
});
