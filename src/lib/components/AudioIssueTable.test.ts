import { fireEvent, render } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { audioHealthStore } from "../stores/audioHealth.svelte";
import { inspectorStore } from "../stores/inspector.svelte";
import { playerStore } from "../stores/player.svelte";
import type { AudioIssueItem, Song } from "../types";
import AudioIssueTable from "./AudioIssueTable.svelte";

function makeSong(overrides: Partial<Song> = {}): Song {
  return {
    id: 1,
    path: "/music/song.flac",
    title: "Song One",
    artist: "Artist One",
    album: "Album One",
    album_artist: null,
    composer: null,
    genre: null,
    year: 2024,
    originalyear: null,
    track: 1,
    disc: 1,
    length_nanosec: 180_000_000_000,
    bitrate: 900,
    samplerate: 44100,
    bitdepth: 16,
    channels: 2,
    filesize: 25_000_000,
    filetype: "FLAC",
    mtime: 1000,
    added: 1700000000,
    rating: 0,
    playcount: 0,
    skipcount: 0,
    lastplayed: null,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    comment: null,
    lyrics: null,
    compilation: false,
    bpm: null,
    initial_key: null,
    grouping: null,
    loved: 0,
    ...overrides,
  } as Song;
}

function makeIssue(overrides: Partial<AudioIssueItem> = {}): AudioIssueItem {
  return {
    song: makeSong(),
    category: "integrity",
    severity: "high",
    issue_code: "empty_file",
    error_detail: "Empty audio file (0 bytes)",
    cutoff_hz: null,
    effective_bit_depth: null,
    effective_sample_rate: null,
    fixable: false,
    checked_at: 1700000100,
    ...overrides,
  };
}

describe("AudioIssueTable.svelte", () => {
  beforeEach(() => {
    audioHealthStore.reset();
    vi.restoreAllMocks();
  });

  it("renders high groups expanded, medium/low collapsed, and toggles collapse on click", async () => {
    const items: AudioIssueItem[] = [
      makeIssue({
        song: makeSong({ id: 1, title: "Broken Track", filesize: 0 }),
        severity: "high",
        issue_code: "empty_file",
      }),
      makeIssue({
        song: makeSong({ id: 2, title: "Lossy Track" }),
        category: "provenance",
        severity: "medium",
        issue_code: "suspected_lossy",
        cutoff_hz: 16000,
      }),
    ];

    const { getByText, queryByText } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
        onLocateInFiles: vi.fn(),
      },
    });

    expect(getByText("Broken Track")).toBeInTheDocument();
    expect(queryByText("Lossy Track")).toBeNull();

    await fireEvent.click(getByText("Suspected Lossy"));
    expect(getByText("Lossy Track")).toBeInTheDocument();
  });

  it("syncs single-row selection with inspectorStore and plays on double-click", async () => {
    const playSpy = vi.spyOn(playerStore, "playSong").mockResolvedValue();
    const setSelSpy = vi.spyOn(inspectorStore, "setSelection");
    const locateSpy = vi.fn();

    const song1 = makeSong({ id: 10, title: "First Broken" });
    const song2 = makeSong({ id: 11, title: "Second Broken" });
    const items: AudioIssueItem[] = [
      makeIssue({ song: song1, issue_code: "empty_file", severity: "high" }),
      makeIssue({ song: song2, issue_code: "empty_file", severity: "high" }),
    ];

    const { container, getAllByText } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
        onLocateInFiles: locateSpy,
      },
    });

    const rows = container.querySelectorAll("[data-audio-issue-row]");
    expect(rows.length).toBe(2);

    await fireEvent.click(rows[0]);
    expect(setSelSpy).toHaveBeenLastCalledWith(expect.stringMatching(/^audio-issue-table-/), song1);

    // Multi-select clears single-song inspector selection
    await fireEvent.click(rows[1], { ctrlKey: true });
    expect(setSelSpy).toHaveBeenLastCalledWith(expect.stringMatching(/^audio-issue-table-/), null);

    // Double-click plays
    await fireEvent.dblClick(rows[0]);
    expect(playSpy).toHaveBeenCalledWith(song1.id);

    // View in Files button
    await fireEvent.click(getAllByText("View in Files")[0]);
    expect(locateSpy).toHaveBeenCalledWith(song1.id);
  });
});
