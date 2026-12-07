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
        { heading: "Microsoft Store:", bullets: ["Holiday Themes"] },
        {
          heading: "All Versions:",
          bullets: ["Added post-update modal", "Improved library scanning"],
        },
      ],
      releaseUrl: "https://github.com/esoltys/luminous/releases",
      onClose,
    });

    expect(screen.getByText("Luminous 2026.12.1 is here")).toBeInTheDocument();
    expect(screen.getByText("Here's a quick look at what's new:")).toBeInTheDocument();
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
