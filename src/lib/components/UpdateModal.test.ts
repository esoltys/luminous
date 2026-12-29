import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import UpdateModal from "./UpdateModal.svelte";
import { i18n } from "../stores/i18n.svelte";

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: vi.fn(),
}));

describe("UpdateModal.svelte", () => {
  beforeEach(() => {
    i18n.currentLocale = "en-CA";
    vi.clearAllMocks();
  });

  it("renders release sections with headings, bullets, and release notes link", async () => {
    const { openExternalUrl } = await import("../utils/openExternalUrl");
    const onClose = vi.fn();

    render(UpdateModal, {
      version: "2026.12.1",
      sections: [
        { release: null, heading: "Microsoft Store:", bullets: ["Holiday Themes"] },
        {
          release: null,
          heading: "All Versions:",
          bullets: ["Added post-update modal", "Improved library scanning"],
        },
      ],
      releaseUrl: "https://github.com/esoltys/luminous/releases",
      onClose,
    });

    expect(screen.getByText("Luminous 2026.12.1 is here")).toBeInTheDocument();
    expect(screen.queryByText("Here's a quick look at what's new:")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Microsoft Store:" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "All Versions:" })).toBeInTheDocument();
    expect(screen.getByText("Holiday Themes")).toBeInTheDocument();
    expect(screen.getByText("Added post-update modal")).toBeInTheDocument();
    expect(screen.getByText("Improved library scanning")).toBeInTheDocument();

    await fireEvent.click(
      screen.getByRole("button", { name: "See all release notes (English only)" }),
    );
    expect(openExternalUrl).toHaveBeenCalledWith("https://github.com/esoltys/luminous/releases");

    await fireEvent.click(screen.getByRole("button", { name: "Got it" }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("titles each release above its sections when the highlights combine several", () => {
    render(UpdateModal, {
      version: "2026.12.3",
      sections: [
        { release: "2026.12 Update 3", heading: "All Versions", bullets: ["Minor bug fixes"] },
        { release: "2026.12 Update 1", heading: "Microsoft Store", bullets: ["Holiday themes"] },
        { release: null, heading: "All Versions", bullets: ["Four new languages"] },
      ],
      releaseUrl: "https://github.com/esoltys/luminous/releases",
      onClose: vi.fn(),
    });

    const headings = screen
      .getAllByRole("heading")
      .map((heading) => `${heading.tagName} ${heading.textContent?.trim()}`);
    expect(headings).toEqual([
      "H1 Luminous 2026.12.3 is here",
      "H2 2026.12 Update 3",
      "H3 All Versions",
      "H2 2026.12 Update 1",
      "H3 Microsoft Store",
      "H3 All Versions",
    ]);
  });

  it("keeps the close button outside the scrolling release notes", () => {
    render(UpdateModal, {
      version: "2026.12.3",
      sections: [{ release: null, heading: "All Versions", bullets: ["Minor bug fixes"] }],
      releaseUrl: "https://github.com/esoltys/luminous/releases",
      onClose: vi.fn(),
    });

    const scroller = screen.getByRole("list").closest(".overflow-y-auto");
    expect(scroller).not.toBeNull();
    expect(scroller).not.toContainElement(screen.getByRole("button", { name: "Got it" }));
  });

  it("renders the hero image below the heading and above the highlights box", async () => {
    render(UpdateModal, {
      version: "2026.12.3",
      hero: {
        url: "https://esoltys.dev/luminous/updates/2026.12.3.png",
        alt: "Holiday themes banner",
      },
      sections: [{ release: null, heading: "All Versions", bullets: ["Holiday themes"] }],
      releaseUrl: "https://github.com/esoltys/luminous/releases",
      onClose: vi.fn(),
    });

    const heading = screen.getByRole("heading", { name: "Luminous 2026.12.3 is here" });
    const heroImg = screen.getByRole("img", { name: "Holiday themes banner" });
    const list = screen.getByRole("list");

    expect(heroImg).toHaveAttribute("src", "https://esoltys.dev/luminous/updates/2026.12.3.png");
    expect(
      heading.compareDocumentPosition(heroImg) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(heroImg.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await fireEvent.error(heroImg);
    expect(screen.queryByRole("img", { name: "Holiday themes banner" })).not.toBeInTheDocument();
  });

  it("renders fallback message when sections are empty", () => {
    render(UpdateModal, {
      version: "2026.12.1",
      sections: [],
      releaseUrl: "https://github.com/esoltys/luminous/releases",
      onClose: vi.fn(),
    });

    expect(screen.getByText("Luminous 2026.12.1 is here")).toBeInTheDocument();
    expect(screen.getByText("You're all set on version 2026.12.1.")).toBeInTheDocument();
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "See all release notes (English only)" }),
    ).toBeInTheDocument();
  });
});
