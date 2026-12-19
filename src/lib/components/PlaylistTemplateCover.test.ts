import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import { RadioIcon } from "phosphor-svelte";
import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";

describe("PlaylistTemplateCover.svelte", () => {
  it("renders a seeded gradient backdrop and double-sized icon with no title text or lineart", () => {
    const { getByTestId, container } = render(PlaylistTemplateCover, {
      props: {
        kind: "decade",
        seed: "42",
      },
    });

    const cover = getByTestId("playlist-template-cover");
    expect(cover).toHaveAttribute("data-playlist-kind", "decade");
    expect(cover).toHaveAttribute("aria-hidden", "true");
    expect(cover.className).toContain("isolate");
    expect(cover.className).toContain("pointer-events-none");
    expect(container.querySelector("[style*='background-image']")).toBeInTheDocument();
  });

  it("produces varying gradient backgrounds for different seeds", () => {
    const first = render(PlaylistTemplateCover, {
      props: { kind: "genre", seed: "1" },
    });
    const second = render(PlaylistTemplateCover, {
      props: { kind: "genre", seed: "2" },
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
    const { getByTestId } = render(PlaylistTemplateCover, {
      props: { kind: "no_genre", seed: "no_genre" },
    });

    expect(getByTestId("playlist-template-cover")).toHaveAttribute(
      "data-playlist-kind",
      "missing_metadata",
    );
  });

  it("replaces CoverStack with customCoverUrl while keeping gradient backdrop and icon", () => {
    const { getByTestId, container } = render(PlaylistTemplateCover, {
      props: {
        kind: "manual",
        seed: "7",
        covers: [
          {
            songId: 101,
            artEmbedded: true,
            artAutomatic: null,
            artManual: null,
          },
        ],
        customCoverUrl: "https://example.com/custom-cover.png",
        hoverEffect: true,
      },
    });

    const cover = getByTestId("playlist-template-cover");
    expect(container.querySelector("[style*='background-image']")).toBeInTheDocument();
    // Top-left kind icon stays rendered in the z-20 overlay
    expect(cover.querySelector(".z-20 svg")).toBeInTheDocument();

    const customImg = getByTestId("playlist-template-custom-cover") as HTMLImageElement;
    expect(customImg).toHaveAttribute("src", "https://example.com/custom-cover.png");
    const frame = customImg.parentElement;
    expect(frame?.className).toContain("w-[78%]");
    expect(frame?.className).toContain("h-[78%]");
    expect(frame?.className).toContain("group-hover:scale-105");
    // CoverStack is not rendered when customCoverUrl is set
    expect(cover.querySelector(".cover-item")).not.toBeInTheDocument();
  });

  it("renders the circular country flag instead of the globe icon when kind is country and countryCode is valid", () => {
    const { getByTestId } = render(PlaylistTemplateCover, {
      props: {
        kind: "country",
        seed: "nl",
        countryCode: "NL",
      },
    });

    const cover = getByTestId("playlist-template-cover");
    const flag = getByTestId("playlist-template-country-flag") as HTMLImageElement;
    expect(flag).toBeInTheDocument();
    expect(flag.getAttribute("src")).toBeTruthy();
    expect(cover.querySelector(".z-20 svg")).not.toBeInTheDocument();
  });

  it("falls back to the globe icon when kind is country without a matching flag", () => {
    const { getByTestId, queryByTestId } = render(PlaylistTemplateCover, {
      props: {
        kind: "country",
        seed: "zz",
        countryCode: "ZZ",
      },
    });

    const cover = getByTestId("playlist-template-cover");
    expect(queryByTestId("playlist-template-country-flag")).not.toBeInTheDocument();
    expect(cover.querySelector(".z-20 svg")).toBeInTheDocument();
  });

  it("replaces the kind glyph with an override, and takes pointer events only with a tooltip (#3009)", () => {
    const plain = render(PlaylistTemplateCover, { props: { kind: "manual", glyph: RadioIcon } });
    const glyph = plain.getByTestId("playlist-corner-glyph");
    expect(glyph.className).toContain("pointer-events-none");
    plain.unmount();
    const tipped = render(PlaylistTemplateCover, {
      props: { kind: "manual", glyph: RadioIcon, glyphTitle: "Hello" },
    });
    expect(tipped.getByTestId("playlist-corner-glyph").className).not.toContain(
      "pointer-events-none",
    );
    expect(tipped.getByTitle("Hello")).toBeInTheDocument();
  });
});
