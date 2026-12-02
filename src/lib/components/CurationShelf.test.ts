import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import CurationShelf from "./CurationShelf.svelte";
import { audioHealthStore } from "../stores/audioHealth.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { picardStore } from "../stores/picard.svelte";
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
  });

  it("renders nothing at all when total curation items is 0 (zero-noise rule)", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(emptyOverview);
      }
      return Promise.resolve(null);
    });

    const { container } = render(CurationShelf);

    await waitFor(() => {
      expect(container.querySelector("[data-testid]")).toBeNull();
      expect(container.textContent?.trim()).toBe("");
    });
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
    expect(await findByText("Add Artwork")).toBeInTheDocument();

    // Verify other 0-count sections are completely omitted (no empty placeholders)
    expect(queryByTestId("curation-incomplete-section")).toBeNull();
    expect(queryByTestId("curation-missing-core-section")).toBeNull();
    expect(queryByTestId("curation-duplicates-section")).toBeNull();
    expect(queryByTestId("curation-audio-health-section")).toBeNull();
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

    const { findByTestId, findByText } = render(CurationShelf);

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
    const albumName = await findByText("In Rainbows");
    await fireEvent.click(albumName);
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

    const reviewBtn = await findByText("Review Missing Tags");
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

    const compareBtn = await findByText("Compare Duplicates");
    await fireEvent.click(compareBtn);

    // Modal opens
    expect(await findByText("Compare Duplicate Pressings")).toBeInTheDocument();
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
    const openInFilesSpy = vi.spyOn(navigationStore, "openInFiles").mockImplementation(() => {});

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

    const mockTarget = {
      source: { type: "folder", id: "source-1", name: "Music" } as any,
      path: ["Corrupt Artist"],
      filename: "Broken Track.flac",
    };

    vi.mocked(invoke).mockImplementation((cmd: string, args: any) => {
      if (cmd === "get_curation_overview") {
        return Promise.resolve(overviewAudio);
      }
      if (cmd === "locate_song_in_files" && args?.songId === 77) {
        return Promise.resolve(mockTarget);
      }
      return Promise.resolve(null);
    });

    const { findByTestId, findByText } = render(CurationShelf);

    expect(await findByTestId("curation-audio-health-section")).toBeInTheDocument();
    expect(await findByText("Broken Track")).toBeInTheDocument();
    expect(await findByText("Empty file")).toBeInTheDocument();
    expect(await findByText("Suspected Lossy")).toBeInTheDocument();

    expect(vi.mocked(listen)).toHaveBeenCalledWith("song-provenance-changed", expect.any(Function));

    const viewFilesBtn = await findByText("View in Files");
    await fireEvent.click(viewFilesBtn);

    await waitFor(() => {
      expect(openInFilesSpy).toHaveBeenCalledWith(mockTarget);
    });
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

    const { findByTestId, findByText, queryByText } = render(CurationShelf);
    expect(await findByText("Empty Song")).toBeInTheDocument();

    await fireEvent.click(await findByTestId("audio-health-category-provenance"));
    expect(queryByText("Empty Song")).toBeNull();
    expect(await findByText("Suspected Lossy")).toBeInTheDocument();

    await fireEvent.click(await findByTestId("audio-health-category-all"));
    await fireEvent.click(await findByTestId("audio-health-severity-high"));
    expect(await findByText("Empty Song")).toBeInTheDocument();
    expect(queryByText("Suspected Lossy")).toBeNull();

    const searchInput = (await findByTestId("audio-health-search")) as HTMLInputElement;
    await fireEvent.input(searchInput, { target: { value: "nonexistent" } });
    expect(await findByTestId("audio-issue-table-empty")).toBeInTheDocument();
  });
});
