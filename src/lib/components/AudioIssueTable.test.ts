import { fireEvent, render } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { audioHealthStore } from "../stores/audioHealth.svelte";
import { inspectorStore } from "../stores/inspector.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { picardStore } from "../stores/picard.svelte";
import { playerStore } from "../stores/player.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { tagEditorStore } from "../stores/tagEditor.svelte";
import type { AudioIssueItem, Song } from "../types";
import AudioIssueTable from "./AudioIssueTable.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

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
    picardStore.path = null;
    vi.restoreAllMocks();
    vi.mocked(invoke).mockResolvedValue(null);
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

    const song1 = makeSong({ id: 10, title: "First Broken" });
    const song2 = makeSong({ id: 11, title: "Second Broken" });
    const items: AudioIssueItem[] = [
      makeIssue({ song: song1, issue_code: "empty_file", severity: "high" }),
      makeIssue({ song: song2, issue_code: "empty_file", severity: "high" }),
    ];

    const { container } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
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
  });

  it("opens right-click context menu for single row and dispatches triage actions", async () => {
    const playSpy = vi.spyOn(playerStore, "playSong").mockResolvedValue();
    const queueSpy = vi.spyOn(playlistsStore, "addSongsToQueue").mockResolvedValue();
    const tagSpy = vi.spyOn(tagEditorStore, "open").mockImplementation(() => {});
    const artistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});
    const albumSpy = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});
    const onReverify = vi.fn();
    const onIgnore = vi.fn();
    const onTrash = vi.fn();

    const song = makeSong({ id: 42, title: "Broken Track", artist: "Artist X", album: "Album Y" });
    const items: AudioIssueItem[] = [
      makeIssue({ song, issue_code: "empty_file", severity: "high" }),
    ];

    const { container, getByRole, getByText } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
        onReverify,
        onIgnore,
        onTrash,
      },
    });

    const row = container.querySelector("[data-audio-issue-row]")!;
    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });

    const menu = getByRole("menu");
    expect(menu).toBeInTheDocument();
    const fixItem = getByText("Fix File").closest("button")!;
    expect(fixItem).toBeDisabled();

    await fireEvent.click(getByText("Re-verify"));
    expect(onReverify).toHaveBeenCalledWith([42]);

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Ignore Warning"));
    expect(onIgnore).toHaveBeenCalledWith([{ song_id: 42, issue_code: "empty_file" }]);

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Move to Trash..."));
    expect(onTrash).toHaveBeenCalledWith([song]);

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Play Song"));
    expect(playSpy).toHaveBeenCalledWith(42);

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Add to Queue"));
    expect(queueSpy).toHaveBeenCalledWith([42]);

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Edit tags"));
    expect(tagSpy).toHaveBeenCalledWith(song, expect.any(Object));

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Go to Artist"));
    expect(artistSpy).toHaveBeenCalledWith("Artist X");

    await fireEvent.contextMenu(row, { clientX: 50, clientY: 60 });
    await fireEvent.click(getByText("Go to Album"));
    expect(albumSpy).toHaveBeenCalledWith("Album Y", 42);
  });

  it("preserves multi-selection on right-click, deduplicates song IDs, and shows Restore when viewing ignored", async () => {
    const onReverify = vi.fn();
    const onRestore = vi.fn();
    const onTrash = vi.fn();

    const song1 = makeSong({ id: 100, title: "Dual Issue Track" });
    const items: AudioIssueItem[] = [
      makeIssue({ song: song1, issue_code: "empty_file", severity: "high" }),
      makeIssue({ song: song1, issue_code: "corrupt_stream", severity: "high" }),
    ];

    const { container, getByText, queryByText } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
        showingIgnored: true,
        onReverify,
        onRestore,
        onTrash,
      },
    });

    const rows = container.querySelectorAll("[data-audio-issue-row]");
    await fireEvent.click(rows[0]);
    await fireEvent.click(rows[1], { ctrlKey: true });

    await fireEvent.contextMenu(rows[1], { clientX: 40, clientY: 50 });

    expect(queryByText("Go to Artist")).toBeNull();
    expect(queryByText("Go to Album")).toBeNull();
    expect(getByText("Restore Warnings")).toBeInTheDocument();

    await fireEvent.click(getByText("Re-verify"));
    expect(onReverify).toHaveBeenCalledWith([100]);

    await fireEvent.contextMenu(rows[1], { clientX: 40, clientY: 50 });
    await fireEvent.click(getByText("Restore Warnings"));
    expect(onRestore).toHaveBeenCalledWith(
      expect.arrayContaining([
        { song_id: 100, issue_code: "empty_file" },
        { song_id: 100, issue_code: "corrupt_stream" },
      ]),
    );

    await fireEvent.contextMenu(rows[1], { clientX: 40, clientY: 50 });
    await fireEvent.click(getByText("Move to Trash..."));
    expect(onTrash).toHaveBeenCalledWith([song1]);
  });

  it("navigates to artist or album detail view when clicking artist or album cells", async () => {
    const artistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});
    const albumSpy = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});

    const song = makeSong({
      id: 77,
      title: "Evolution",
      artist: "Nothing But Thieves",
      album: "Moral Panic",
    });
    const items: AudioIssueItem[] = [
      {
        song,
        category: "integrity",
        severity: "high",
        issue_code: "damaged_audio_data",
        error_detail: "Corrupt frame",
        cutoff_hz: null,
        effective_bit_depth: null,
        effective_sample_rate: null,
        fixable: true,
        repair_kind: "ffmpeg",
        checked_at: 1000,
      },
    ];

    const { getByRole } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
        onReverify: vi.fn(),
        onTrash: vi.fn(),
      },
    });

    await fireEvent.click(getByRole("button", { name: "Nothing But Thieves" }));
    expect(artistSpy).toHaveBeenCalledWith("Nothing But Thieves");

    await fireEvent.click(getByRole("button", { name: "Moral Panic" }));
    expect(albumSpy).toHaveBeenCalledWith("Moral Panic", 77);
  });

  it("displays track artist but links to album_artist when album_artist is set", async () => {
    const artistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});

    const song = makeSong({
      id: 78,
      title: "Out of Place",
      artist: "Tricky & Marta",
      album_artist: "Tricky",
      album: "Different When It's Silent",
    });
    const items: AudioIssueItem[] = [
      makeIssue({ song, issue_code: "damaged_audio_data", severity: "high" }),
    ];

    const { getByRole } = render(AudioIssueTable, {
      props: {
        items,
        filter: { query: "", severity: "all", category: "all" },
        onReverify: vi.fn(),
        onTrash: vi.fn(),
      },
    });

    const btn = getByRole("button", { name: "Tricky & Marta" });
    expect(btn).toHaveAttribute("title", "View artist: Tricky");
    await fireEvent.click(btn);
    expect(artistSpy).toHaveBeenCalledWith("Tricky");
    artistSpy.mockRestore();
  });
});
