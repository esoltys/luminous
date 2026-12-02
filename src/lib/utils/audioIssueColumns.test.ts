import { describe, expect, it } from "vitest";
import type { AudioIssueItem, Song } from "../types";
import { audioIssueRowKey, buildAudioIssueRows, formatAudioIssueDetail } from "./audioIssueColumns";

function makeSong(overrides: Partial<Song> = {}): Song {
  return {
    id: 1,
    path: "/music/track.flac",
    title: "Track",
    artist: "Artist",
    album: "Album",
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

describe("audioIssueColumns", () => {
  it("formats concise per-song detail strings across issue types", () => {
    expect(
      formatAudioIssueDetail(
        makeIssue({
          category: "provenance",
          severity: "medium",
          issue_code: "suspected_lossy",
          cutoff_hz: 16000,
          error_detail: null,
        }),
      ),
    ).toContain("16.0");

    expect(
      formatAudioIssueDetail(
        makeIssue({
          song: makeSong({ samplerate: 96000 }),
          category: "provenance",
          severity: "low",
          issue_code: "suspected_upsampled",
          effective_sample_rate: 44100,
          error_detail: null,
        }),
      ),
    ).toBe("44.1 → 96.0 kHz");

    expect(
      formatAudioIssueDetail(
        makeIssue({
          song: makeSong({ bitdepth: 24 }),
          category: "provenance",
          severity: "low",
          issue_code: "padded_bit_depth",
          effective_bit_depth: 16,
          error_detail: null,
        }),
      ),
    ).toBe("16-in-24 bit");

    expect(
      formatAudioIssueDetail(
        makeIssue({
          song: makeSong({ filesize: 0 }),
          issue_code: "empty_file",
        }),
      ),
    ).toBe("0 bytes");
  });

  it("groups by issue_code ordered high -> medium -> low and respects collapse state", () => {
    const items: AudioIssueItem[] = [
      makeIssue({
        song: makeSong({ id: 1, title: "Low Track" }),
        severity: "low",
        issue_code: "checksum_mismatch",
      }),
      makeIssue({
        song: makeSong({ id: 2, title: "High B" }),
        severity: "high",
        issue_code: "empty_file",
      }),
      makeIssue({
        song: makeSong({ id: 3, title: "High A" }),
        severity: "high",
        issue_code: "empty_file",
      }),
      makeIssue({
        song: makeSong({ id: 4, title: "Med Track" }),
        category: "provenance",
        severity: "medium",
        issue_code: "suspected_lossy",
        cutoff_hz: 16000,
      }),
    ];

    const { rows, groups } = buildAudioIssueRows(
      items,
      { query: "", severity: "all", category: "all" },
      "title",
      true,
      (_code, sev) => sev !== "high",
    );

    expect(groups.map((g) => g.issueCode)).toEqual([
      "empty_file",
      "suspected_lossy",
      "checksum_mismatch",
    ]);

    // High group expanded (2 items), medium/low collapsed (header only), sorted High A (3) before High B (2)
    expect(rows.map((r) => r.key)).toEqual([
      "group:empty_file",
      "3:empty_file",
      "2:empty_file",
      "group:suspected_lossy",
      "group:checksum_mismatch",
    ]);

    // Sorted alphabetically by title within high group: High A before High B
    const itemRows = rows.filter((r) => r.kind === "item");
    expect(itemRows.map((r) => r.item.song.title)).toEqual(["High A", "High B"]);
  });

  it("filters by query, severity, and category and keeps composite keys distinct", () => {
    const sharedSong = makeSong({
      id: 42,
      title: "Dual Issue",
      artist: "Miles",
      path: "/jazz/a.flac",
    });
    const items: AudioIssueItem[] = [
      makeIssue({
        song: sharedSong,
        category: "integrity",
        severity: "low",
        issue_code: "checksum_mismatch",
      }),
      makeIssue({
        song: sharedSong,
        category: "provenance",
        severity: "medium",
        issue_code: "suspected_lossy",
        cutoff_hz: 15500,
      }),
    ];

    expect(audioIssueRowKey(items[0])).not.toBe(audioIssueRowKey(items[1]));

    const provOnly = buildAudioIssueRows(
      items,
      { query: "miles", severity: "medium", category: "provenance" },
      "title",
      true,
      () => false,
    );
    expect(provOnly.filteredCount).toBe(1);
    expect(provOnly.groups[0].issueCode).toBe("suspected_lossy");
  });
});
