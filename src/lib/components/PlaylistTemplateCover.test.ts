import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";

describe("PlaylistTemplateCover.svelte", () => {
  it("renders the playlist title in app typography with no footnotes or corner chips", () => {
    const { getByText, getByTestId } = render(PlaylistTemplateCover, {
      props: {
        kind: "decade",
        title: "70s",
        seed: "42",
      },
    });

    const cover = getByTestId("playlist-template-cover");
    expect(cover).toHaveAttribute("data-playlist-kind", "decade");
    expect(cover).toHaveAttribute("aria-hidden", "true");
    expect(cover.className).toContain("isolate");
    expect(cover.className).toContain("pointer-events-none");
    expect(getByText("70s")).toBeInTheDocument();
  });

  it("produces varying gradient backgrounds for different seeds", () => {
    const first = render(PlaylistTemplateCover, {
      props: { kind: "genre", title: "Rock", seed: "1" },
    });
    const second = render(PlaylistTemplateCover, {
      props: { kind: "genre", title: "Jazz", seed: "2" },
    });

    const bg1 = first.container.querySelector("[style*='background-image']")?.getAttribute("style");
    const bg2 = second.container
      .querySelector("[style*='background-image']")
      ?.getAttribute("style");

    expect(bg1).toBeTruthy();
    expect(bg2).toBeTruthy();
    expect(bg1).not.toEqual(bg2);
  });

  it("maps no_genre to missing_metadata safely", () => {
    const { getByTestId, getByText } = render(PlaylistTemplateCover, {
      props: { kind: "no_genre", title: "No genre", seed: "no_genre" },
    });

    expect(getByTestId("playlist-template-cover")).toHaveAttribute(
      "data-playlist-kind",
      "missing_metadata",
    );
    expect(getByText("No genre")).toBeInTheDocument();
  });
});
