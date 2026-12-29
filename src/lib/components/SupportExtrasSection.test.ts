import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import SupportExtrasSection from "./SupportExtrasSection.svelte";
import { i18n } from "../stores/i18n.svelte";
import { openExternalUrl } from "../utils/openExternalUrl";
import { BANDCAMP_ALBUM_URL, REDBUBBLE_SHIRT_URL } from "../utils/supportLinks";

vi.mock("../utils/openExternalUrl", () => ({ openExternalUrl: vi.fn() }));

describe("SupportExtrasSection.svelte", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await i18n.setLocale("en-CA");
  });

  it("renders both static support cards without iframes", () => {
    const { container, getByRole, queryByText } = render(SupportExtrasSection);

    expect(getByRole("heading", { name: "Music & merch" })).toBeInTheDocument();
    expect(getByRole("heading", { name: "Luminous" })).toBeInTheDocument();
    expect(getByRole("heading", { name: "Lift Each Other Up" })).toBeInTheDocument();
    expect(queryByText(/2024/)).toBeNull();
    expect(container.querySelector("iframe")).toBeNull();
  });

  it.each([
    ["Open on Bandcamp", BANDCAMP_ALBUM_URL],
    ["View on Redbubble", REDBUBBLE_SHIRT_URL],
  ])("opens the right external URL from %s", async (label, url) => {
    const { getByRole } = render(SupportExtrasSection);

    await fireEvent.click(getByRole("button", { name: label }));
    expect(openExternalUrl).toHaveBeenCalledWith(url);
  });

  it("uses local bundled artwork for both cards", () => {
    const { container } = render(SupportExtrasSection);
    const srcs = [...container.querySelectorAll("img")].map((img) => img.getAttribute("src"));

    expect(srcs).toEqual(["support/luminous-album.jpg", "support/lift-each-other-up-shirt.jpg"]);
  });

  it("localizes copy in Canadian French", async () => {
    await i18n.setLocale("fr-CA");
    const { getByRole } = render(SupportExtrasSection);

    expect(getByRole("heading", { name: "Musique et produits dérivés" })).toBeInTheDocument();
    expect(getByRole("button", { name: "Ouvrir sur Bandcamp" })).toBeInTheDocument();
    expect(getByRole("button", { name: "Voir sur Redbubble" })).toBeInTheDocument();
  });
});
