import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import NewReleasePill from "./NewReleasePill.svelte";
import type { FreshReleaseItem } from "../types";

const mockOpenExternalUrl = vi.fn();

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: (url: string) => mockOpenExternalUrl(url),
}));

function makeRelease(overrides: Partial<FreshReleaseItem> = {}): FreshReleaseItem {
  return {
    release_group_mbid: "rg-1",
    release_mbid: "rel-1",
    release_name: "Can We Please Have Fun",
    artist_key: "kings of leon",
    artist_name: "Kings of Leon",
    artist_mbid: "mbid-kol",
    release_date: "2026-11-20",
    primary_type: "Album",
    caa_release_mbid: null,
    artist_plays_90d: 42,
    ...overrides,
  };
}

describe("NewReleasePill", () => {
  beforeEach(() => {
    mockOpenExternalUrl.mockClear();
  });

  it("renders nothing when releases list is empty", () => {
    const { container } = render(NewReleasePill, {
      props: { releases: [], onDismiss: vi.fn() },
    });
    expect(container.textContent?.trim()).toBe("");
  });

  it("renders release title, date, opens MusicBrainz link, and dismisses", async () => {
    const onDismiss = vi.fn();
    const { getByText, getByRole } = render(NewReleasePill, {
      props: {
        releases: [makeRelease()],
        onDismiss,
      },
    });

    expect(getByText("New Release")).toBeTruthy();
    expect(getByText("Can We Please Have Fun")).toBeTruthy();
    expect(getByText(/November 20, 2026/)).toBeTruthy();

    await fireEvent.click(getByText("Can We Please Have Fun"));
    expect(mockOpenExternalUrl).toHaveBeenCalledWith("https://musicbrainz.org/release-group/rg-1");

    await fireEvent.click(getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledWith("rg-1");
  });
});
