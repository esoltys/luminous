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

function song(id: number): Song {
  return {
    id,
    title: `Song ${id}`,
    artist: "Artist",
    album: `Album ${id}`,
    art_manual: `https://covers.test/${id}.jpg`,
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
