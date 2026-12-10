import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { tick } from "svelte";
import MixDetailView from "./MixDetailView.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { MixSummary, Song } from "../types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

function song(id: number, title: string): Song {
  return {
    id,
    source: "local_file",
    filetype: "FLAC",
    path: `/music/${id}.flac`,
    title,
    artist: `Artist ${id}`,
    album: `Album ${id}`,
    album_artist: `Artist ${id}`,
    genre: "Indie",
    track: id,
    disc: 1,
    year: 2022,
    compilation: false,
    length_nanosec: 180_000_000_000,
    beginning_nanosec: 0,
    end_nanosec: 180_000_000_000,
    rating: 0,
    playcount: 0,
    skipcount: 0,
    art_embedded: false,
    art_unset: false,
    unavailable: false,
    loved: 0,
    is_instrumental: false,
    not_included: false,
    isLive: false,

    bpm_detected: false,

    key_detected: false,
  };
}

const initialSongs = [song(1, "Alpha Track"), song(2, "Beta Track"), song(3, "Gamma Track")];

const dailySummary: MixSummary = {
  key: "daily:1",
  kind: { type: "daily", number: 1 },
  seedArtists: ["Artist 1", "Artist 2"],
  songCount: 3,
  coverSongs: initialSongs,
  updated: 1_700_000_000,
};

const onRepeatSummary: MixSummary = {
  key: "on_repeat",
  kind: { type: "on_repeat" },
  seedArtists: [],
  songCount: 3,
  coverSongs: initialSongs,
  updated: 1_700_000_000,
};

let mockSummaries: MixSummary[] = [];
let mockSongs: Song[] = [];

function renderedTitles(container: HTMLElement): string[] {
  return Array.from(container.querySelectorAll("[data-song-row]")).map((row) => {
    const key = row.getAttribute("data-key");
    const match = mockSongs.find((s) => String(s.id) === key);
    return match?.title ?? row.textContent ?? "";
  });
}

describe("MixDetailView.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.searchQuery = "";
    collectionStore.directories = [];
    mockSummaries = [dailySummary, onRepeatSummary];
    mockSongs = [...initialSongs];

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_mixes") return mockSummaries;
      if (cmd === "get_mix_songs") return [...mockSongs];
      return undefined;
    });
  });

  it("removes a song via the row remove button in a Daily Mix", async () => {
    const { findByText, getAllByTitle, queryByText } = render(MixDetailView, {
      mixKey: "daily:1",
    });
    await findByText("Beta Track");

    const removeButtons = getAllByTitle("Remove from mix");
    expect(removeButtons).toHaveLength(3);

    await fireEvent.click(removeButtons[1]);

    expect(queryByText("Beta Track")).toBeNull();
    expect(invoke).toHaveBeenCalledWith("remove_mix_songs", {
      mixKey: "daily:1",
      songIds: [2],
    });
  });

  it("removes multiple selected songs via the selection toolbar", async () => {
    const { findByText, getByText, queryByText } = render(MixDetailView, {
      mixKey: "daily:1",
    });
    const rowOne = (await findByText("Alpha Track")).closest("[data-song-row]")!;
    const rowThree = getByText("Gamma Track").closest("[data-song-row]")!;

    await fireEvent.click(rowOne);
    await fireEvent.click(rowThree, { ctrlKey: true });

    await fireEvent.click(getByText("Remove selected"));

    expect(queryByText("Alpha Track")).toBeNull();
    expect(queryByText("Gamma Track")).toBeNull();
    expect(getByText("Beta Track")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("remove_mix_songs", {
      mixKey: "daily:1",
      songIds: [1, 3],
    });
  });

  it("removes selected songs on Delete key, except when typing in an input", async () => {
    const { findByText, getByText, queryByText, container } = render(MixDetailView, {
      mixKey: "daily:1",
    });
    const rowTwo = (await findByText("Beta Track")).closest("[data-song-row]")!;
    await fireEvent.click(rowTwo);

    const input = document.createElement("input");
    container.appendChild(input);
    await fireEvent.keyDown(input, { key: "Delete" });
    expect(getByText("Beta Track")).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("remove_mix_songs", expect.anything());

    await fireEvent.keyDown(window, { key: "Delete" });
    expect(queryByText("Beta Track")).toBeNull();
    expect(invoke).toHaveBeenCalledWith("remove_mix_songs", {
      mixKey: "daily:1",
      songIds: [2],
    });
  });

  it("removes via the context menu in a Daily Mix", async () => {
    const { findByText, getByRole, queryByText } = render(MixDetailView, {
      mixKey: "daily:1",
    });
    const rowOne = (await findByText("Alpha Track")).closest("[data-song-row]")!;

    await fireEvent.contextMenu(rowOne, { clientX: 50, clientY: 50 });
    const removeItem = getByRole("menuitem", { name: "Remove from mix" });
    await fireEvent.click(removeItem);

    expect(queryByText("Alpha Track")).toBeNull();
    expect(invoke).toHaveBeenCalledWith("remove_mix_songs", {
      mixKey: "daily:1",
      songIds: [1],
    });
  });

  it("reorders songs via pointer drag-and-drop down and up", async () => {
    const { findByText, getByText, container } = render(MixDetailView, {
      mixKey: "daily:1",
    });
    await findByText("Alpha Track");

    const rowOne = getByText("Alpha Track").closest("[data-song-row]")! as HTMLElement;
    const rowThree = getByText("Gamma Track").closest("[data-song-row]")! as HTMLElement;
    document.elementFromPoint = vi.fn().mockReturnValue(rowThree);

    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 20 });
    await fireEvent.pointerUp(window);

    expect(invoke).toHaveBeenCalledWith("reorder_mix_songs", {
      mixKey: "daily:1",
      songIds: [1],
      beforeSongId: null,
    });
    expect(renderedTitles(container)).toEqual(["Beta Track", "Gamma Track", "Alpha Track"]);

    // Now drag Alpha Track (at index 2) upward onto Beta Track (at index 0).
    const movedAlpha = getByText("Alpha Track").closest("[data-song-row]")! as HTMLElement;
    const firstBeta = getByText("Beta Track").closest("[data-song-row]")! as HTMLElement;
    document.elementFromPoint = vi.fn().mockReturnValue(firstBeta);

    await fireEvent.pointerDown(movedAlpha, { button: 0, clientX: 0, clientY: 20 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 0 });
    await fireEvent.pointerUp(window);

    expect(invoke).toHaveBeenCalledWith("reorder_mix_songs", {
      mixKey: "daily:1",
      songIds: [1],
      beforeSongId: 2,
    });
    expect(renderedTitles(container)).toEqual(["Alpha Track", "Beta Track", "Gamma Track"]);
  });

  it("disables drag reordering while searching", async () => {
    const { findByText, getByText } = render(MixDetailView, { mixKey: "daily:1" });
    await findByText("Alpha Track");

    collectionStore.searchQuery = "Track";
    await tick();

    const rowOne = getByText("Alpha Track").closest("[data-song-row]")! as HTMLElement;
    const rowThree = getByText("Gamma Track").closest("[data-song-row]")! as HTMLElement;
    document.elementFromPoint = vi.fn().mockReturnValue(rowThree);

    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 20 });
    await fireEvent.pointerUp(window);
    expect(invoke).not.toHaveBeenCalledWith("reorder_mix_songs", expect.anything());
  });

  it("disables drag reordering when sorted by a column", async () => {
    const { findByText, getByText } = render(MixDetailView, { mixKey: "daily:1" });
    await findByText("Alpha Track");

    await fireEvent.click(getByText("Title").closest("button")!);
    await findByText(/Title\s*▲/);

    const rowOne = getByText("Alpha Track").closest("[data-song-row]")! as HTMLElement;
    const rowThree = getByText("Gamma Track").closest("[data-song-row]")! as HTMLElement;
    document.elementFromPoint = vi.fn().mockReturnValue(rowThree);

    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 20 });
    await fireEvent.pointerUp(window);
    expect(invoke).not.toHaveBeenCalledWith("reorder_mix_songs", expect.anything());
  });

  it("keeps On Repeat read-only (no remove buttons, context item, toolbar remove, or reorder)", async () => {
    const { findByText, getByText, queryByTitle, queryByText, queryByRole } = render(
      MixDetailView,
      { mixKey: "on_repeat" },
    );
    await findByText("Alpha Track");

    expect(queryByTitle("Remove from mix")).toBeNull();

    const rowOne = getByText("Alpha Track").closest("[data-song-row]")! as HTMLElement;
    const rowThree = getByText("Gamma Track").closest("[data-song-row]")! as HTMLElement;
    await fireEvent.click(rowOne);
    expect(queryByText("Remove selected")).toBeNull();

    await fireEvent.contextMenu(rowOne, { clientX: 50, clientY: 50 });
    expect(queryByRole("menuitem", { name: "Remove from mix" })).toBeNull();

    document.elementFromPoint = vi.fn().mockReturnValue(rowThree);
    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 20 });
    await fireEvent.pointerUp(window);
    expect(invoke).not.toHaveBeenCalledWith("reorder_mix_songs", expect.anything());
  });

  it("reloads the mix if remove_mix_songs fails", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_mixes") return mockSummaries;
      if (cmd === "get_mix_songs") return [...mockSongs];
      if (cmd === "remove_mix_songs") throw new Error("disk full");
      return undefined;
    });

    const { findByText, getAllByTitle } = render(MixDetailView, { mixKey: "daily:1" });
    await findByText("Beta Track");

    await fireEvent.click(getAllByTitle("Remove from mix")[1]);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("remove_mix_songs", {
        mixKey: "daily:1",
        songIds: [2],
      });
    });
    expect(await findByText("Beta Track")).toBeInTheDocument();
  });

  it("allows selecting and removing an unavailable song in a Daily Mix", async () => {
    mockSongs = [initialSongs[0], { ...initialSongs[1], unavailable: true }, initialSongs[2]];

    const { findByText, getByRole, queryByText } = render(MixDetailView, {
      mixKey: "daily:1",
    });
    const unavailableRow = (await findByText("Beta Track")).closest("[data-song-row]")!;

    await fireEvent.contextMenu(unavailableRow, { clientX: 50, clientY: 50 });
    await fireEvent.click(getByRole("menuitem", { name: "Remove from mix" }));

    expect(queryByText("Beta Track")).toBeNull();
    expect(invoke).toHaveBeenCalledWith("remove_mix_songs", {
      mixKey: "daily:1",
      songIds: [2],
    });
  });

  it("renders an expanded fit-mode cover mosaic in the header (#2753)", async () => {
    const { findByText } = render(MixDetailView, { mixKey: "daily:1" });
    await findByText("Alpha Track");

    const mosaic = document.querySelector(".h-36.flex-1.justify-end");
    expect(mosaic).not.toBeNull();
    expect(mosaic?.parentElement).toHaveClass("flex-1", "justify-end");
  });
});
