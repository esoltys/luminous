import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor, within } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import CurationShelf from "./CurationShelf.svelte";
import { audioHealthStore } from "../stores/audioHealth.svelte";
import { ffmpegStore } from "../stores/ffmpeg.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { picardStore } from "../stores/picard.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import type { AudioIssueItem, CurationOverview, Song } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

describe("CurationShelf.svelte", () => {
  const emptyOverview: CurationOverview = {
    unillustrated_albums: [],
    incomplete_albums: [],
    missing_core_tags_song_ids: [],
    suspected_provenance_songs: [],
    duplicate_groups: [],
    corrupt_songs: [],
    integrity_warnings: [],
    audio_issues: [],
  };

  beforeEach(() => {
    vi.clearAllMocks();
    audioHealthStore.reset();
    picardStore.path = null;
    ffmpegStore.available = false;
    ffmpegStore.path = null;
    ffmpegStore.version = null;
  });

  it("renders only the healthy Audio Health checklist when total curation items is 0", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(emptyOverview);
      }
      return Promise.resolve(null);
    });

    const { queryByTestId, findByTestId, findByText, findAllByText } = render(CurationShelf);

    expect(await findByTestId("curation-audio-health-section")).toBeInTheDocument();
    expect(await findByTestId("audio-health-checklist")).toBeInTheDocument();
    expect(await findByText("Health report")).toBeInTheDocument();
    expect(await findByText("Background checks active")).toBeInTheDocument();
    expect(await findByText("File integrity")).toBeInTheDocument();
    expect(await findByText("Lossless provenance")).toBeInTheDocument();
    expect(await findAllByText("No issues")).toHaveLength(2);

    expect(queryByTestId("curation-unillustrated-section")).toBeNull();
    expect(queryByTestId("curation-incomplete-section")).toBeNull();
    expect(queryByTestId("curation-missing-core-section")).toBeNull();
    expect(queryByTestId("curation-duplicates-section")).toBeNull();
  });

  it("renders Last scan timestamp on the healthy checklist and lets users open Ignored issues", async () => {
    const ignoredSong = makeSong({
      id: 99,
      title: "Ignored Track",
      path: "/music/ignored.flac",
      filetype: "FLAC",
    });
    const overviewWithLastScanAndDismissed: CurationOverview = {
      ...emptyOverview,
      audio_health_last_scan_at: 1700000000,
      dismissed_audio_issues: [
        {
          song: ignoredSong,
          category: "integrity",
          severity: "high",
          issue_code: "empty_file",
          error_detail: "Empty audio file (0 bytes)",
          cutoff_hz: null,
          effective_bit_depth: null,
          effective_sample_rate: null,
          fixable: false,
          checked_at: 1700000000,
        },
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewWithLastScanAndDismissed);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, findByText, queryByTestId } = render(CurationShelf);

    expect(await findByTestId("audio-health-checklist")).toBeInTheDocument();
    expect(await findByText(/Last scan:/)).toBeInTheDocument();

    const ignoredToggle = await findByTestId("audio-health-ignored-toggle");
    expect(ignoredToggle).toHaveTextContent("Ignored (1)");
    await fireEvent.click(ignoredToggle);

    expect(queryByTestId("audio-health-checklist")).toBeNull();
    expect(await findByText("Ignored Track")).toBeInTheDocument();
  });

  it("renders only unillustrated albums section when unillustrated count > 0 and others are 0", async () => {
    const overviewWithArt: CurationOverview = {
      ...emptyOverview,
      unillustrated_albums: [
        {
          album_key: "album-1",
          album: "Amnesiac",
          artist: "Radiohead",
          year: 2001,
          track_count: 11,
          disc_count: 1,
          art_embedded: false,
          art_automatic: null,
          art_manual: null,
          genre: "Art Rock",
          rating: -1,
          sample_song_id: 101,
          song_ids: [101, 102],
        },
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewWithArt);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, queryByTestId, findByText } = render(CurationShelf);

    expect(await findByTestId("curation-unillustrated-section")).toBeInTheDocument();
    expect(await findByText("Amnesiac")).toBeInTheDocument();
    expect(await findByText("Add artwork")).toBeInTheDocument();

    // Verify other 0-count sections are omitted while Audio Health shows its healthy checklist
    expect(queryByTestId("curation-incomplete-section")).toBeNull();
    expect(queryByTestId("curation-missing-core-section")).toBeNull();
    expect(queryByTestId("curation-duplicates-section")).toBeNull();
    expect(await findByTestId("curation-audio-health-section")).toBeInTheDocument();
    expect(await findByTestId("audio-health-checklist")).toBeInTheDocument();
  });

  it("renders incomplete albums with unnumbered badge and triggers navigation & picard handoff", async () => {
    picardStore.path = "C:\\Program Files\\MusicBrainz Picard\\picard.exe";
    const openSongsSpy = vi.spyOn(picardStore, "openSongs").mockResolvedValue();
    const viewAlbumSpy = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});

    const overviewIncomplete: CurationOverview = {
      ...emptyOverview,
      incomplete_albums: [
        {
          album_key: "album-2",
          album: "In Rainbows",
          artist: "Radiohead",
          year: 2007,
          track_count: 10,
          disc_count: 1,
          art_embedded: true,
          art_automatic: null,
          art_manual: null,
          genre: "Art Rock",
          rating: 1.0,
          sample_song_id: 201,
          song_ids: [201, 202, 203],
          unnumbered_count: 3,
          duplicate_track_number_count: 0,
        },
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewIncomplete);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, findByText, findByRole } = render(CurationShelf);

    const section = await findByTestId("curation-incomplete-section");
    expect(section).toBeInTheDocument();
    expect(await findByText("3 unnumbered songs")).toBeInTheDocument();

    // Verify incomplete albums render in a single-column flex list to avoid suffix collision (#1934)
    const listContainer = section.querySelector(".flex.flex-col.gap-3");
    expect(listContainer).not.toBeNull();

    // Clicking Picard button triggers picardStore.openSongs
    const picardBtn = await findByText("Open in Picard");
    await fireEvent.click(picardBtn);
    expect(openSongsSpy).toHaveBeenCalledWith([201, 202, 203]);

    // Clicking album card navigates to album
    const albumCard = await findByRole("button", { name: /^In Rainbows/ });
    await fireEvent.click(albumCard);
    expect(viewAlbumSpy).toHaveBeenCalledWith("In Rainbows", undefined, "album-2");
  });

  it("renders missing core metadata card and clicking button calls navigationStore.viewAutoPlaylist", async () => {
    const viewAutoPlaylistSpy = vi
      .spyOn(navigationStore, "viewAutoPlaylist")
      .mockImplementation(() => {});

    const overviewMissingCore: CurationOverview = {
      ...emptyOverview,
      missing_core_tags_song_ids: Array.from({ length: 7 }, (_, i) => 9000 + i),
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewMissingCore);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, findByText } = render(CurationShelf);

    expect(await findByTestId("curation-missing-core-section")).toBeInTheDocument();
    expect(await findByText("7 songs missing core tags")).toBeInTheDocument();

    const reviewBtn = await findByText("Review missing tags");
    await fireEvent.click(reviewBtn);

    expect(viewAutoPlaylistSpy).toHaveBeenCalledWith({ kind: "missing_metadata" });
  });

  it("renders duplicate recordings card and clicking button opens modal", async () => {
    const overviewDuplicates: CurationOverview = {
      ...emptyOverview,
      duplicate_groups: [
        {
          group_key: "dup-1",
          title: "Karma Police",
          artist: "Radiohead",
          album: "OK Computer",
          candidates: [
            {
              song: { id: 1, title: "Karma Police", artist: "Radiohead" } as any,
              playlist_count: 1,
              tags: ["Rock"],
              provenance: null,
            },
            {
              song: { id: 2, title: "Karma Police", artist: "Radiohead" } as any,
              playlist_count: 0,
              tags: [],
              provenance: null,
            },
          ],
        },
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewDuplicates);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, findByText } = render(CurationShelf);

    expect(await findByTestId("curation-duplicates-section")).toBeInTheDocument();
    expect(await findByText("1 duplicate recording group")).toBeInTheDocument();

    const compareBtn = await findByText("Compare duplicates…");
    await fireEvent.click(compareBtn);

    // Modal opens
    expect(await findByText("Compare duplicate pressings")).toBeInTheDocument();
  });

  function makeSong(overrides: Partial<Song> = {}): Song {
    return {
      id: 55,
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

  function makeAudioIssue(overrides: Partial<AudioIssueItem> = {}): AudioIssueItem {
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

  it("renders unified Audio Health & Provenance table and listens to song-provenance-changed", async () => {
    const overviewAudio: CurationOverview = {
      ...emptyOverview,
      audio_issues: [
        makeAudioIssue({
          song: makeSong({ id: 77, title: "Broken Track", artist: "Corrupt Artist", filesize: 0 }),
          category: "integrity",
          severity: "high",
          issue_code: "empty_file",
        }),
        makeAudioIssue({
          song: makeSong({ id: 55, title: "Paranoid Android", artist: "Radiohead" }),
          category: "provenance",
          severity: "medium",
          issue_code: "suspected_lossy",
          cutoff_hz: 16000,
          error_detail: null,
        }),
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewAudio);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, findByText } = render(CurationShelf);

    expect(await findByTestId("curation-audio-health-section")).toBeInTheDocument();
    expect(await findByText("Broken Track")).toBeInTheDocument();
    expect(await findByText("Empty file")).toBeInTheDocument();
    expect(await findByText("Suspected lossy")).toBeInTheDocument();

    expect(vi.mocked(listen)).toHaveBeenCalledWith("song-provenance-changed", expect.any(Function));
  });

  it("handles Show all / Show less toggle for lists with more than 6 albums", async () => {
    const albums = Array.from({ length: 8 }, (_, i) => ({
      album_key: `album-${i + 1}`,
      album: `Album ${i + 1}`,
      artist: "Test Artist",
      year: 2020 + i,
      track_count: 10,
      disc_count: 1,
      art_embedded: false,
      art_automatic: null,
      art_manual: null,
      genre: "Rock",
      rating: -1,
      sample_song_id: 100 + i,
      song_ids: [100 + i],
    }));

    const overviewMany: CurationOverview = {
      ...emptyOverview,
      unillustrated_albums: albums,
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewMany);
      }
      return Promise.resolve(null);
    });

    const { findByText, queryByText } = render(CurationShelf);

    expect(await findByText("Album 1")).toBeInTheDocument();
    expect(await findByText("Album 6")).toBeInTheDocument();
    expect(queryByText("Album 7")).toBeNull();

    const showAllBtn = await findByText("Show all (8)");
    await fireEvent.click(showAllBtn);

    expect(await findByText("Album 7")).toBeInTheDocument();
    expect(await findByText("Album 8")).toBeInTheDocument();

    const showLessBtn = await findByText("Show less");
    await fireEvent.click(showLessBtn);

    expect(queryByText("Album 7")).toBeNull();
  });

  it("filters Audio Health & Provenance by severity, category, and search query", async () => {
    const overviewMixed: CurationOverview = {
      ...emptyOverview,
      audio_issues: [
        makeAudioIssue({
          song: makeSong({ id: 1, title: "Empty Song", artist: "Alpha", filesize: 0 }),
          category: "integrity",
          severity: "high",
          issue_code: "empty_file",
        }),
        makeAudioIssue({
          song: makeSong({ id: 2, title: "Lossy Song", artist: "Beta" }),
          category: "provenance",
          severity: "medium",
          issue_code: "suspected_lossy",
          cutoff_hz: 16000,
          error_detail: null,
        }),
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewMixed);
      }
      return Promise.resolve(null);
    });

    const { findByRole, findByTestId, findByText, queryByText } = render(CurationShelf);
    expect(await findByText("Empty Song")).toBeInTheDocument();

    const categoryGroup = within(await findByRole("group", { name: "Filter by category" }));
    const severityGroup = within(await findByRole("group", { name: "Filter by severity" }));

    await fireEvent.click(categoryGroup.getByRole("button", { name: "Provenance" }));
    expect(queryByText("Empty Song")).toBeNull();
    expect(await findByText("Suspected lossy")).toBeInTheDocument();

    await fireEvent.click(categoryGroup.getByRole("button", { name: "All" }));
    await fireEvent.click(severityGroup.getByRole("button", { name: /^High/ }));
    expect(await findByText("Empty Song")).toBeInTheDocument();
    expect(queryByText("Suspected lossy")).toBeNull();

    const searchInput = (await findByTestId("audio-health-search")) as HTMLInputElement;
    await fireEvent.input(searchInput, { target: { value: "nonexistent" } });
    expect(await findByTestId("audio-issue-table-empty")).toBeInTheDocument();
  });

  it("supports group Re-verify, Ignored toggle/restore, and Trash confirmation modal", async () => {
    const activeIssue = makeAudioIssue({
      song: makeSong({ id: 1, title: "Empty Song", filesize: 0 }),
      category: "integrity",
      severity: "high",
      issue_code: "empty_file",
    });
    const ignoredIssue = makeAudioIssue({
      song: makeSong({ id: 2, title: "Ignored Track" }),
      category: "integrity",
      severity: "high",
      issue_code: "checksum_mismatch",
    });

    const overviewWithIgnored: CurationOverview = {
      ...emptyOverview,
      audio_issues: [activeIssue],
      dismissed_audio_issues: [ignoredIssue],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") return Promise.resolve(overviewWithIgnored);
      if (cmd === "reverify_audio_issues") return Promise.resolve(1);
      if (cmd === "undismiss_audio_issues") return Promise.resolve(1);
      if (cmd === "trash_audio_issue_files") {
        return Promise.resolve({ trashed_count: 1, failed: [] });
      }
      return Promise.resolve(null);
    });

    const { container, findByTestId, findByText, getByText } = render(CurationShelf);
    expect(await findByText("Empty Song")).toBeInTheDocument();

    // Group header Re-verify button
    const startTaskSpy = vi.spyOn(tasksStore, "startTask");
    const groupHeader = container.querySelector('[data-audio-issue-group="empty_file"]')!;
    const reverifyBtn = groupHeader.querySelector(
      "button:not([aria-expanded])",
    ) as HTMLButtonElement;
    await fireEvent.click(reverifyBtn);
    expect(startTaskSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        id: "audio-health-reverify",
        total: 1,
      }),
    );
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("reverify_audio_issues", { songIds: [1] });
    });

    // Ignored toggle chip switches to dismissed items and allows Restore
    const ignoredChip = await findByTestId("audio-health-ignored-toggle");
    expect(ignoredChip).toHaveTextContent("Ignored (1)");
    await fireEvent.click(ignoredChip);
    expect(await findByText("Ignored Track")).toBeInTheDocument();

    const ignoredRow = container.querySelector("[data-audio-issue-row]")!;
    await fireEvent.contextMenu(ignoredRow, { clientX: 20, clientY: 20 });
    await fireEvent.click(getByText("Restore warning"));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("undismiss_audio_issues", {
        items: [{ song_id: 2, issue_code: "checksum_mismatch" }],
      });
    });

    // Switch back to active and test Move to Trash... confirmation modal
    await fireEvent.click(await findByTestId("audio-health-ignored-toggle"));
    const activeRow = container.querySelector("[data-audio-issue-row]")!;
    await fireEvent.contextMenu(activeRow, { clientX: 20, clientY: 20 });
    await fireEvent.click(getByText("Move to Trash…"));

    expect(await findByText("Move files to Trash?")).toBeInTheDocument();
    await fireEvent.click(getByText("Move to Trash"));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("trash_audio_issue_files", { songIds: [1] });
    });
  });

  it("gates FFmpeg repairs when unavailable and shows per-issue caveats + Trash note when available", async () => {
    const song: Song = {
      id: 10,
      title: "Damaged Track",
      artist: "Artist",
      album: "Album",
      path: "/music/damaged.flac",
      filetype: "flac",
      duration_secs: 180,
      filesize: 1000,
    } as unknown as Song;

    const overviewWithFfmpegIssue: CurationOverview = {
      ...emptyOverview,
      audio_issues: [
        {
          song,
          category: "integrity",
          severity: "high",
          issue_code: "damaged_audio_data",
          error_detail: "Corrupt FLAC audio frame",
          cutoff_hz: null,
          effective_bit_depth: null,
          effective_sample_rate: null,
          fixable: true,
          repair_kind: "ffmpeg",
          checked_at: 1000,
        },
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") return Promise.resolve(overviewWithFfmpegIssue);
      if (cmd === "fix_audio_issues") {
        return Promise.resolve({
          fixed_ids: [10],
          skipped: 0,
          reclassified_count: 0,
          errors: [],
        });
      }
      return Promise.resolve(null);
    });

    const { findByRole, findByText, getByRole } = render(CurationShelf);
    const fixAllDisabled = await findByRole("button", { name: "Fix all (1)" });
    expect(fixAllDisabled).toBeDisabled();

    ffmpegStore.available = true;
    ffmpegStore.path = "/usr/bin/ffmpeg";

    let fixAllEnabled!: HTMLElement;
    await waitFor(() => {
      fixAllEnabled = getByRole("button", { name: "Fix all (1)" });
      expect(fixAllEnabled).toBeEnabled();
    });

    await fireEvent.click(fixAllEnabled);

    expect(await findByText("Repair audio files?")).toBeInTheDocument();
    expect(await findByText(/Lossy repair — decodes with error resilience/i)).toBeInTheDocument();
    expect(await findByText(/Original files are moved to the Trash/i)).toBeInTheDocument();

    const startTaskSpy = vi.spyOn(tasksStore, "startTask");
    await fireEvent.click(await findByRole("button", { name: "Fix file" }));
    expect(startTaskSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        id: "audio-health-repair",
        total: 1,
      }),
    );
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("fix_audio_issues", { songIds: [10] });
    });
  });

  it("preserves Audio Health filter query, severity, and category across unmount/remount", async () => {
    const song: Song = {
      id: 11,
      title: "Evolution",
      artist: "Nothing But Thieves",
      album: "Moral Panic",
      path: "/music/evolution.flac",
      filetype: "flac",
      duration_secs: 200,
      filesize: 2000,
    } as unknown as Song;

    const overviewWithIssue: CurationOverview = {
      ...emptyOverview,
      audio_issues: [
        {
          song,
          category: "provenance",
          severity: "low",
          issue_code: "suspected_upsampled",
          error_detail: null,
          cutoff_hz: 22000,
          effective_bit_depth: null,
          effective_sample_rate: 44100,
          fixable: true,
          repair_kind: "ffmpeg",
          checked_at: 1000,
        },
      ],
    };

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") return Promise.resolve(overviewWithIssue);
      return Promise.resolve(null);
    });

    const first = render(CurationShelf);
    const search = (await first.findByTestId("audio-health-search")) as HTMLInputElement;
    await fireEvent.input(search, { target: { value: "Evolution" } });
    await fireEvent.click(
      within(first.getByRole("group", { name: "Filter by severity" })).getByRole("button", {
        name: /^Low/,
      }),
    );
    await fireEvent.click(
      within(first.getByRole("group", { name: "Filter by category" })).getByRole("button", {
        name: "Provenance",
      }),
    );
    first.unmount();

    const second = render(CurationShelf);
    const remountedSearch = (await second.findByTestId("audio-health-search")) as HTMLInputElement;
    expect(remountedSearch.value).toBe("Evolution");
    expect(
      within(second.getByRole("group", { name: "Filter by severity" })).getByRole("button", {
        name: /^Low/,
      }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(
      within(second.getByRole("group", { name: "Filter by category" })).getByRole("button", {
        name: "Provenance",
      }),
    ).toHaveAttribute("aria-pressed", "true");
  });
});
