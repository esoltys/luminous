import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import type { Song } from "../types";

const { rasterizeShareCard } = vi.hoisted(() => ({
  rasterizeShareCard: vi.fn(async () => new Blob(["card"], { type: "image/png" })),
}));

vi.mock("../utils/shareCard", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../utils/shareCard")>()),
  rasterizeShareCard,
  toDataUri: async (uri: string) => uri,
}));

vi.mock("../stores/theme.svelte", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../stores/theme.svelte")>()),
  extractColorsFromImage: async () => ({}),
}));

import ShareModal from "./ShareModal.svelte";

function song(id: number, overrides: Partial<Song> = {}): Song {
  return {
    id,
    title: `Song ${id}`,
    artist: "Artist",
    album: `Album ${id}`,
    art_manual: `https://covers.test/${id}.jpg`,
    ...overrides,
  } as Song;
}

/** Cover URIs of the most recent card render. */
function lastCardCovers(): string[] {
  const calls = rasterizeShareCard.mock.calls as unknown as [
    { coverStackDataUris: { uri: string }[] },
  ][];
  return calls.at(-1)![0].coverStackDataUris.map((c) => c.uri);
}

describe("ShareModal cover shuffle (#2595)", () => {
  beforeEach(() => {
    rasterizeShareCard.mockClear();
    URL.createObjectURL = vi.fn(() => "blob:preview");
    URL.revokeObjectURL = vi.fn();
  });

  it("re-samples a playlist card's covers when the die is clicked", async () => {
    const songs = Array.from({ length: 40 }, (_, i) => song(i + 1));
    render(ShareModal, {
      entity: { kind: "playlist", title: "Mix", songs },
      onClose: () => {},
    });

    const die = await screen.findByRole("button", { name: "Shuffle covers" });
    await waitFor(() => expect(lastCardCovers().length).toBeGreaterThan(1));
    const before = lastCardCovers();

    // 16 of 40 distinct covers: a fresh seed picking the same ones in the same order is negligible.
    await fireEvent.click(die);
    await waitFor(() => expect(lastCardCovers().join()).not.toBe(before.join()));
    expect(lastCardCovers().length).toBe(before.length);
  });

  it("hides the die when a reshuffle can't change the card", async () => {
    render(ShareModal, {
      entity: { kind: "playlist", title: "Single", songs: [song(1)] },
      onClose: () => {},
    });

    await waitFor(() => expect(rasterizeShareCard).toHaveBeenCalled());
    expect(screen.queryByRole("button", { name: "Shuffle covers" })).toBeNull();
  });
});

describe("ShareModal playlist artist list (#2900)", () => {
  beforeEach(() => {
    rasterizeShareCard.mockClear();
    URL.createObjectURL = vi.fn(() => "blob:preview");
    URL.revokeObjectURL = vi.fn();
  });

  it("passes unnumbered artist rows instead of songs and labels the toggle 'Artists'", async () => {
    const songs = [
      song(1, { title: "First Song", artist: "Artist One" }),
      song(2, { title: "Second Song", artist: "Artist Two" }),
      song(3, { title: "Third Song", artist: "Artist Two" }),
    ];
    render(ShareModal, {
      entity: { kind: "playlist", title: "Mix", songs },
      onClose: () => {},
    });

    await waitFor(() => expect(rasterizeShareCard).toHaveBeenCalled());
    const lastOptions = (
      rasterizeShareCard.mock.calls.at(-1) as unknown as [
        { tracks?: { number?: number | null; title: string; secondary?: string | null }[] },
      ]
    )[0];
    expect(lastOptions.tracks).toEqual([
      { number: null, title: "Artist Two" },
      { number: null, title: "Artist One" },
    ]);
    expect(screen.getByRole("switch", { name: "Artists" })).toBeTruthy();
    expect(screen.queryByRole("switch", { name: "Song info" })).toBeNull();
  });

  it("hides the Artists toggle when a playlist has no artist rows (e.g. live radio stations)", async () => {
    const stations = [song(1, { title: "Radio One", artist: "Radio One", isLive: true })];
    render(ShareModal, {
      entity: {
        kind: "playlist",
        title: "Stations",
        songs: stations,
        playlistKind: "station_list",
      },
      onClose: () => {},
    });

    await waitFor(() => expect(rasterizeShareCard).toHaveBeenCalled());
    expect(screen.queryByRole("switch", { name: "Artists" })).toBeNull();
    expect(screen.queryByRole("switch", { name: "Song info" })).toBeNull();
  });
});

describe("ShareModal export size", () => {
  it("renders the card at the one preview and export scale", async () => {
    rasterizeShareCard.mockClear();
    URL.createObjectURL = vi.fn(() => "blob:preview");
    URL.revokeObjectURL = vi.fn();
    render(ShareModal, {
      entity: { kind: "playlist", title: "Mix", songs: [song(1)] },
      onClose: () => {},
    });

    await waitFor(() => expect(rasterizeShareCard).toHaveBeenCalled());
    expect(rasterizeShareCard).toHaveBeenLastCalledWith(expect.anything(), 1.5);
  });
});
