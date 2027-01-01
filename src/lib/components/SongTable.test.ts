import "@testing-library/jest-dom";
import { formatDate } from "../utils/formatters";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import SongTable, { type SongTableRow } from "./SongTable.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { inspectorStore } from "../stores/inspector.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { songDrag } from "../stores/songDrag.svelte";
import { provenanceStore } from "../stores/provenance.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import type { ProvenanceVerdict, Song } from "../types";

const baseSong: Song = {
  id: 1,
  source: "local_file",
  filetype: "MP3",
  path: "/music/test.mp3",
  title: "Test Track",
  artist: "Test Artist",
  album: "Test Album",
  album_artist: "",
  composer: "",
  genre: "",
  track: 1,
  disc: 1,
  year: 2024,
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

function renderTable(rows: SongTableRow[]) {
  return render(SongTable, {
    props: {
      rows,
      mode: "track",
      leadingColumnWidth: "3rem",
      colDefaults: {},
      sortField: "title",
      sortAsc: true,
      onToggleSort: () => {},
      onRowDoubleClick: () => {},
      onRowContextMenu: () => {},
      onRate: () => {},
      onEditTags: () => {},
    },
  });
}

describe("SongTable.svelte — Album column (#428)", () => {
  beforeEach(() => {
    collectionStore.visibleColumns.album = true;
  });

  it("renders an em-dash for a song with no album", () => {
    const song: Song = { ...baseSong, album: "" };
    const { getByText, queryByText } = renderTable([{ key: "1", song }]);

    expect(getByText("—")).toBeInTheDocument();
    expect(queryByText(/unknown album/i)).not.toBeInTheDocument();
  });

  it("renders the album LinkButton when the album is present", () => {
    const { getByText } = renderTable([{ key: "1", song: baseSong }]);

    expect(getByText("Test Album")).toBeInTheDocument();
  });
});

describe("SongTable.svelte — Last Played column", () => {
  const baseSong: Song = {
    id: 1,
    source: "local_file",
    filetype: "MP3",
    path: "/music/test.mp3",
    title: "Test Track",
    artist: "Test Artist",
    album: "Test Album",
    album_artist: "",
    composer: "",
    genre: "",
    track: 1,
    disc: 1,
    year: 2024,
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

  beforeEach(() => {
    collectionStore.visibleColumns.lastplayed = true;
    // Relative times depend on the clock: pin it to midday so "N minutes ago" can't
    // cross midnight into "Yesterday" and results don't vary between runs.
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2024, 5, 15, 12, 0, 0));
  });

  function renderTable(rows: SongTableRow[]) {
    return render(SongTable, {
      props: {
        rows,
        mode: "track",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "title",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick: () => {},
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
      },
    });
  }

  it("renders an em-dash for a song with no last played timestamp", () => {
    const song: Song = { ...baseSong, lastplayed: undefined };
    const { getByText } = renderTable([{ key: "1", song }]);

    expect(getByText("—")).toBeInTheDocument();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("renders relative time for a recently played song", () => {
    const nowSec = Math.floor(Date.now() / 1000);
    const song: Song = { ...baseSong, lastplayed: nowSec - 15 * 60 }; // 15 mins ago
    const { getByText } = renderTable([{ key: "1", song }]);

    expect(getByText("15 minutes ago")).toBeInTheDocument();
  });

  it("renders absolute date for a song played over 6 days ago", () => {
    const tenDaysAgoSec = Math.floor(Date.now() / 1000) - 10 * 24 * 3600;
    const song: Song = { ...baseSong, lastplayed: tenDaysAgoSec };
    const expectedDate = formatDate(tenDaysAgoSec);
    const { getByText } = renderTable([{ key: "1", song }]);

    expect(getByText(expectedDate)).toBeInTheDocument();
  });
});

describe("SongTable.svelte — Library column (#1842)", () => {
  const song = (id: number, source: Song["source"], path: string) =>
    ({ id, title: `Song ${id}`, source, filetype: "MP3", path }) as Song;

  beforeEach(() => {
    collectionStore.visibleColumns.album = false;
    collectionStore.visibleColumns.lastplayed = false;
    collectionStore.visibleColumns.library = true;
    collectionStore.directories = [];
    collectionStore.webdavServers = [];
  });
  afterEach(() => {
    collectionStore.visibleColumns.library = false;
  });

  function renderTable(rows: SongTableRow[]) {
    return render(SongTable, {
      props: {
        rows,
        mode: "track",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "title",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick: () => {},
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
      },
    });
  }

  it("labels a file opened from outside the library", () => {
    const { getByText } = renderTable([
      { key: "1", song: song(1, "opened_file", "E:/Lorde/a.flac") },
    ]);
    expect(getByText("Not in library")).toBeInTheDocument();
  });

  it("doesn't label a library song outside any known folder", () => {
    const { queryByText } = renderTable([
      { key: "1", song: song(1, "local_file", "/elsewhere/a.flac") },
    ]);
    expect(queryByText("Not in library")).not.toBeInTheDocument();
  });
});

describe("SongTable.svelte — info sidebar selection", () => {
  const song = (id: number) =>
    ({ id, title: `Song ${id}`, source: "local_file", filetype: "MP3" }) as Song;

  function renderTable(rows: SongTableRow[], selectedKeys: Set<string>) {
    return render(SongTable, {
      props: {
        rows,
        mode: "track",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "title",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick: () => {},
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
        selectedKeys,
      },
    });
  }

  beforeEach(() => inspectorStore.clearAll());

  it("reports a single selected song and clears when the table unmounts", () => {
    const rows = [
      { key: "1", song: song(1) },
      { key: "2", song: song(2) },
    ];
    const { unmount } = renderTable(rows, new Set(["2"]));
    expect(inspectorStore.subject).toMatchObject({ source: "selection", song: { id: 2 } });
    unmount();
    expect(inspectorStore.subject).toBeNull();
  });

  it("reports nothing for a multi-selection", () => {
    const rows = [
      { key: "1", song: song(1) },
      { key: "2", song: song(2) },
    ];
    renderTable(rows, new Set(["1", "2"]));
    expect(inspectorStore.subject).toBeNull();
  });
});

describe("SongTable.svelte — windowing (#1898)", () => {
  const song = (id: number): Song => ({
    id,
    source: "local_file",
    filetype: "MP3",
    path: `/music/${id}.mp3`,
    title: `Track ${id}`,
    artist: "Artist",
    album: "Album",
    album_artist: "",
    composer: "",
    genre: "",
    track: id,
    disc: 1,
    year: 2024,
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
  });

  function renderInScroller(rows: SongTableRow[]) {
    const scroller = document.createElement("div");
    scroller.style.overflowY = "auto";
    document.body.appendChild(scroller);
    const result = render(SongTable, {
      target: scroller,
      props: {
        rows,
        mode: "position",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "position",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick: () => {},
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
      },
    });
    return { ...result, scroller };
  }

  afterEach(() => {
    document.body.innerHTML = "";
  });

  it("draws only a window of a long list, inside a sizer holding its full height (#1992)", () => {
    const rows = Array.from({ length: 5000 }, (_, i) => ({ key: String(i), song: song(i) }));
    const { container } = renderInScroller(rows);

    const drawn = container.querySelectorAll("[data-song-row]");
    expect(drawn.length).toBeGreaterThan(0);
    expect(drawn.length).toBeLessThan(100);

    const block = drawn[0].parentElement!;
    const sizer = block.parentElement!;
    const rowHeight = parseFloat((drawn[0] as HTMLElement).style.height);
    // The sizer's height is the whole list, whatever window is drawn, so a window swap can't shrink the page.
    expect(parseFloat(sizer.style.height)).toBe(5000 * rowHeight);
    expect(parseFloat(block.style.top)).toBe(
      Number((drawn[0] as HTMLElement).dataset.key) * rowHeight,
    );
  });

  it("moves the window when its scrolling ancestor scrolls", async () => {
    const rows = Array.from({ length: 5000 }, (_, i) => ({ key: String(i), song: song(i) }));
    const { container, scroller } = renderInScroller(rows);
    // jsdom has no layout: place the table body as a real scroller would.
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      const top = this === scroller ? 0 : -scroller.scrollTop;
      return {
        top,
        bottom: top,
        left: 0,
        right: 0,
        width: 0,
        height: 0,
        x: 0,
        y: top,
        toJSON() {},
      } as DOMRect;
    });
    const rowHeight = parseFloat(
      (container.querySelector("[data-song-row]") as HTMLElement).style.height,
    );

    scroller.scrollTop = 3000 * rowHeight;
    scroller.dispatchEvent(new Event("scroll"));
    await tick();

    expect(container.querySelector('[data-key="0"]')).toBeNull();
    expect(container.querySelector('[data-key="3000"]')).not.toBeNull();
    vi.restoreAllMocks();
  });

  it("draws a divider row together with its divider", () => {
    const rows: SongTableRow[] = [
      { key: "0", song: song(0) },
      { key: "1", song: song(1), dividerBefore: "Auto continue" },
    ];
    const { getByRole } = renderInScroller(rows);
    expect(getByRole("separator", { name: "Auto continue" })).toBeInTheDocument();
  });

  it("scrollToKey scrolls to a row that is not drawn yet", async () => {
    const rows = Array.from({ length: 5000 }, (_, i) => ({ key: String(i), song: song(i) }));
    const { component, container, scroller } = renderInScroller(rows);
    expect(container.querySelector('[data-key="3000"]')).toBeNull();

    (component as unknown as { scrollToKey: (key: string) => void }).scrollToKey("3000");
    const rowHeight = parseFloat(
      (container.querySelector("[data-song-row]") as HTMLElement).style.height,
    );
    expect(scroller.scrollTop).toBeGreaterThan(2999 * rowHeight);
  });
});

describe("SongTable.svelte — dragging songs out (#1974)", () => {
  const makeSong = (id: number, title: string): Song => ({
    id,
    source: "local_file",
    filetype: "MP3",
    path: `/music/${id}.mp3`,
    title,
    artist: "Artist",
    album: "Album",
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
  });
  const rows: SongTableRow[] = [
    { key: "a", song: makeSong(1, "One"), underlyingIndex: 0 },
    { key: "b", song: makeSong(2, "Two"), underlyingIndex: 1 },
    { key: "c", song: makeSong(3, "Three"), underlyingIndex: 2 },
  ];

  // jsdom has no layout: drop targets get a fixed box at (10..110, 20..60), and each test
  // points elementFromPoint at the row under the cursor where it needs one.
  function placeTarget(attrs: Record<string, string>) {
    const el = document.createElement("button");
    Object.assign(el.dataset, attrs);
    el.getBoundingClientRect = () =>
      ({ left: 10, right: 110, top: 20, bottom: 60, width: 100, height: 40 }) as DOMRect;
    document.body.appendChild(el);
  }
  const OVER_TARGET = { clientX: 50, clientY: 40 };
  const originalElementFromPoint = document.elementFromPoint;

  let addToQueue: ReturnType<typeof vi.spyOn>;
  let addToPlaylist: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    addToQueue = vi.spyOn(playlistsStore, "addSongsToQueue").mockResolvedValue();
    addToPlaylist = vi.spyOn(playlistsStore, "addSongsToPlaylist").mockResolvedValue();
    document.elementFromPoint = () => null;
  });
  afterEach(() => {
    document.elementFromPoint = originalElementFromPoint;
    document.body.innerHTML = "";
    songDrag.end();
    vi.restoreAllMocks();
  });

  function renderTable(extra: Record<string, unknown> = {}) {
    return render(SongTable, {
      props: {
        rows,
        mode: "position",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "title",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick: () => {},
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
        ...extra,
      },
    });
  }
  const row = (key: string) => document.querySelector<HTMLElement>(`[data-key="${key}"]`)!;
  const isSelected = (key: string) => row(key).className.includes("bg-brand-accent/20");

  it("adds the selected songs to the Queue and leaves the selection as it was", async () => {
    placeTarget({ dropTarget: "queue" });
    renderTable({ selectedKeys: new Set(["a", "c"]) });

    await fireEvent.pointerDown(row("a"), { button: 0, clientX: 300, clientY: 300 });
    await fireEvent.pointerMove(window, OVER_TARGET);
    expect(songDrag.payload?.songIds).toEqual([1, 3]);
    expect(songDrag.dropTarget).toEqual({ kind: "queue" });

    await fireEvent.pointerUp(window, OVER_TARGET);
    await fireEvent.click(row("a")); // the click the release produces
    await tick();

    expect(addToQueue).toHaveBeenCalledWith([1, 3]);
    expect(isSelected("a") && isSelected("c")).toBe(true);
    expect(isSelected("b")).toBe(false);
  });

  it("drags only the pressed row when it isn't part of the selection", async () => {
    placeTarget({ dropTarget: "playlist", playlistId: "9", playlistName: "Road Trip" });
    renderTable({ selectedKeys: new Set(["a", "c"]) });

    await fireEvent.pointerDown(row("b"), { button: 0, clientX: 300, clientY: 300 });
    await fireEvent.pointerMove(window, OVER_TARGET);
    await fireEvent.pointerUp(window, OVER_TARGET);

    expect(addToPlaylist).toHaveBeenCalledWith(9, [2]);
  });

  it("still selects on a plain click, and a click after an earlier drag isn't swallowed", async () => {
    renderTable();
    // A drag released away from any target, with no click following it.
    await fireEvent.pointerDown(row("a"), { button: 0, clientX: 300, clientY: 300 });
    await fireEvent.pointerMove(window, { clientX: 500, clientY: 500 });
    await fireEvent.pointerUp(window, { clientX: 500, clientY: 500 });

    await fireEvent.pointerDown(row("b"), { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerUp(window, { clientX: 0, clientY: 0 });
    await fireEvent.click(row("b"));
    await tick();

    expect(isSelected("b")).toBe(true);
    expect(addToQueue).not.toHaveBeenCalled();
  });

  it("reorders when released over a row of a reorderable table", async () => {
    placeTarget({ dropTarget: "queue" });
    const onReorder = vi.fn();
    renderTable({ onReorder });

    await fireEvent.pointerDown(row("a"), { button: 0, clientX: 300, clientY: 300 });
    document.elementFromPoint = () => row("c");
    await fireEvent.pointerMove(window, { clientX: 300, clientY: 340 });
    await fireEvent.pointerUp(window, { clientX: 300, clientY: 340 });

    expect(onReorder).toHaveBeenCalledWith(0, 2, ["a"]);
    expect(addToQueue).not.toHaveBeenCalled();
  });

  it("adds instead of reordering when a reorderable row is released on a target", async () => {
    placeTarget({ dropTarget: "queue" });
    const onReorder = vi.fn();
    renderTable({ onReorder, dragSourcePlaylistId: 9 });

    await fireEvent.pointerDown(row("a"), { button: 0, clientX: 300, clientY: 300 });
    document.elementFromPoint = () => row("c"); // passes over another row on the way
    await fireEvent.pointerMove(window, { clientX: 300, clientY: 340 });
    await fireEvent.pointerMove(window, OVER_TARGET);
    await fireEvent.pointerUp(window, OVER_TARGET);

    expect(addToQueue).toHaveBeenCalledWith([1]);
    expect(onReorder).not.toHaveBeenCalled();
  });

  it("does nothing when a playlist's songs are released on that same playlist", async () => {
    placeTarget({ dropTarget: "playlist", playlistId: "9", playlistName: "Road Trip" });
    const onReorder = vi.fn();
    renderTable({ onReorder, dragSourcePlaylistId: 9 });

    await fireEvent.pointerDown(row("a"), { button: 0, clientX: 300, clientY: 300 });
    await fireEvent.pointerMove(window, OVER_TARGET);
    expect(songDrag.dropTarget).toBeNull();
    await fireEvent.pointerUp(window, OVER_TARGET);

    expect(addToPlaylist).not.toHaveBeenCalled();
    expect(onReorder).not.toHaveBeenCalled();
  });
});

describe("SongTable.svelte — Format column and verification icon", () => {
  it("renders ShieldCheck icon next to FLAC for verified songs", () => {
    collectionStore.visibleColumns.format = true;
    provenanceStore.verdicts = new Map<number, ProvenanceVerdict>([[42, "authentic"]]);

    const flacSong: Song = {
      ...baseSong,
      id: 42,
      filetype: "FLAC",
    };

    const { getByText, container } = renderTable([{ key: "42", song: flacSong }]);

    expect(getByText("FLAC")).toBeInTheDocument();
    const icon = container.querySelector('span[title="Authentic lossless"] svg');
    expect(icon).not.toBeNull();
  });

  it("marks suspected lossy songs with a labelled warning instead of the authentic shield", () => {
    collectionStore.visibleColumns.format = true;
    provenanceStore.verdicts = new Map<number, ProvenanceVerdict>([[42, "suspected_lossy"]]);

    const flacSong: Song = {
      ...baseSong,
      id: 42,
      filetype: "FLAC",
    };

    const { getByText, getByRole, container } = renderTable([{ key: "42", song: flacSong }]);

    expect(getByText("FLAC")).toBeInTheDocument();
    expect(container.querySelector('span[title="Authentic lossless"]')).toBeNull();
    expect(getByRole("img", { name: "Suspected lossy" })).toBeInTheDocument();
  });

  it("omits ShieldCheck icon for unverified FLAC songs", () => {
    collectionStore.visibleColumns.format = true;
    provenanceStore.verdicts = new Map();

    const flacSong: Song = {
      ...baseSong,
      id: 99,
      filetype: "FLAC",
    };

    const { getByText, container } = renderTable([{ key: "99", song: flacSong }]);

    expect(getByText("FLAC")).toBeInTheDocument();
    expect(container.querySelector('[data-testid="format-verdict"]')).toBeNull();
  });
});

describe("SongTable.svelte — keyboard model (#2642)", () => {
  function threeRows(extra: Partial<Parameters<typeof render>[1]> = {}) {
    const rows: SongTableRow[] = [1, 2, 3].map((id) => ({
      key: String(id),
      song: { ...baseSong, id, title: `Song ${id}` },
    }));
    const onRowDoubleClick = vi.fn();
    const result = render(SongTable, {
      props: {
        rows,
        mode: "track",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "title",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick,
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
        ...extra,
      },
    });
    const dataRows = () => [...result.container.querySelectorAll<HTMLElement>("[data-song-row]")];
    return { ...result, dataRows, onRowDoubleClick };
  }

  it("is a grid with a single tab stop", () => {
    const { container, dataRows } = threeRows();
    expect(container.querySelector("[role='grid']")).not.toBeNull();
    expect(dataRows().map((r) => r.tabIndex)).toEqual([0, -1, -1]);
  });

  it("Enter plays the row but not when it comes from a control inside it", async () => {
    const { dataRows, onRowDoubleClick } = threeRows();
    await fireEvent.keyDown(dataRows()[1], { key: "Enter" });
    expect(onRowDoubleClick).toHaveBeenCalledTimes(1);
    const inner = dataRows()[1].querySelector("button") as HTMLElement;
    await fireEvent.keyDown(inner, { key: "Enter" });
    expect(onRowDoubleClick).toHaveBeenCalledTimes(1);
  });

  it("ArrowDown moves focus and the tab stop to the next row", async () => {
    const { dataRows } = threeRows();
    dataRows()[0].focus();
    await fireEvent.keyDown(dataRows()[0], { key: "ArrowDown" });
    await vi.waitFor(() => expect(document.activeElement).toBe(dataRows()[1]));
    expect(dataRows().map((r) => r.tabIndex)).toEqual([-1, 0, -1]);
  });

  it("Space toggles selection and Shift+ArrowDown extends it", async () => {
    const { dataRows } = threeRows();
    await fireEvent.keyDown(dataRows()[0], { key: " " });
    expect(dataRows()[0]).toHaveAttribute("aria-selected", "true");
    await fireEvent.keyDown(dataRows()[0], { key: "ArrowDown", shiftKey: true });
    await fireEvent.keyDown(dataRows()[1], { key: "ArrowDown", shiftKey: true });
    expect(dataRows().map((r) => r.getAttribute("aria-selected"))).toEqual([
      "true",
      "true",
      "true",
    ]);
    await fireEvent.keyDown(dataRows()[0], { key: " " });
    expect(dataRows()[0]).toHaveAttribute("aria-selected", "false");
  });

  it("Shift+F10 opens the context menu for the row", async () => {
    const onRowContextMenu = vi.fn();
    const { dataRows } = threeRows({ onRowContextMenu });
    await fireEvent.keyDown(dataRows()[2], { key: "F10", shiftKey: true });
    expect(onRowContextMenu).toHaveBeenCalledTimes(1);
    expect(onRowContextMenu.mock.calls[0][1].key).toBe("3");
  });

  it("Alt+ArrowDown reorders when the table is reorderable", async () => {
    const rows: SongTableRow[] = [1, 2, 3].map((id, i) => ({
      key: String(id),
      underlyingIndex: i,
      song: { ...baseSong, id },
    }));
    const onReorder = vi.fn();
    const { dataRows } = threeRows({ rows, onReorder });
    await fireEvent.keyDown(dataRows()[0], { key: "ArrowDown", altKey: true });
    expect(onReorder).toHaveBeenCalledWith(0, 1, ["1"]);
    await fireEvent.keyDown(dataRows()[0], { key: "ArrowUp", altKey: true });
    expect(onReorder).toHaveBeenCalledTimes(1);
  });
});

describe("SongTable.svelte — artist link routing (#2756)", () => {
  function renderSong(overrides: Partial<Song>) {
    const song: Song = { ...baseSong, ...overrides };
    return render(SongTable, {
      props: {
        rows: [{ key: String(song.id), song }],
        mode: "track",
        leadingColumnWidth: "3rem",
        colDefaults: {},
        sortField: "title",
        sortAsc: true,
        onToggleSort: () => {},
        onRowDoubleClick: () => {},
        onRowContextMenu: () => {},
        onRate: () => {},
        onEditTags: () => {},
      },
    });
  }

  it("displays track artist but links to album_artist when album_artist is set", async () => {
    const viewArtistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});
    const { getByRole } = renderSong({
      id: 201,
      artist: "Tricky & Mitch Sanders",
      album_artist: "Tricky",
    });

    const btn = getByRole("button", { name: "Tricky & Mitch Sanders" });
    expect(btn).toHaveAttribute("title", "View artist: Tricky");
    await fireEvent.click(btn);
    expect(viewArtistSpy).toHaveBeenCalledWith("Tricky");
    viewArtistSpy.mockRestore();
  });

  it("falls back to per-token artist links when album_artist is empty", async () => {
    const viewArtistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});
    const { getByRole } = renderSong({
      id: 202,
      artist: "Artist One; Artist Two",
      album_artist: "",
    });

    await fireEvent.click(getByRole("button", { name: "Artist Two" }));
    expect(viewArtistSpy).toHaveBeenCalledWith("Artist Two");
    viewArtistSpy.mockRestore();
  });
});

describe("SongTable.svelte — inline metadata bidi direction", () => {
  beforeEach(() => {
    collectionStore.visibleColumns.album = true;
  });

  it("sets dir='auto' on truncated title, artist, and album cells", () => {
    const { getByText, getByRole } = renderTable([
      {
        key: "1",
        song: {
          ...baseSong,
          title: "Always September",
          artist: "Ashe",
          album: "Girl of Your Dreams",
        },
      },
    ]);

    expect(getByText("Always September")).toHaveAttribute("dir", "auto");
    expect(getByRole("button", { name: "Ashe" })).toHaveAttribute("dir", "auto");
    expect(getByRole("button", { name: "Girl of Your Dreams" })).toHaveAttribute("dir", "auto");
  });
});

describe("SongTable.svelte — detected vs. tagged BPM and key (#2810)", () => {
  beforeEach(() => {
    collectionStore.visibleColumns.bpm = true;
    collectionStore.visibleColumns.initial_key = true;
  });

  afterEach(() => {
    collectionStore.visibleColumns.bpm = false;
    collectionStore.visibleColumns.initial_key = false;
  });

  it("prefixes detected BPM/key with ~ and distinguishes tooltips from tagged values", () => {
    const { getByText } = renderTable([
      {
        key: "1",
        song: {
          ...baseSong,
          id: 1,
          bpm: 88,
          bpm_detected: true,
          initial_key: "Am",
          key_detected: true,
        },
      },
      {
        key: "2",
        song: {
          ...baseSong,
          id: 2,
          bpm: 176,
          bpm_detected: false,
          initial_key: "C",
          key_detected: false,
        },
      },
    ]);

    const titled = (text: string) => getByText(text).closest("[title]");
    expect(titled("~88")).toHaveAttribute("title", "Estimated from audio");
    expect(titled("~Am")).toHaveAttribute("title", "Estimated from audio");
    expect(titled("176")).toHaveAttribute("title", "From file tags or manual edit");
    expect(titled("C")).toHaveAttribute("title", "From file tags or manual edit");
  });

  it("isolates the value left-to-right so the ~ mark stays in front in RTL locales (#3199)", () => {
    const { getByText } = renderTable([
      { key: "1", song: { ...baseSong, id: 1, bpm: 174, bpm_detected: true } },
    ]);

    const value = getByText("~174");
    expect(value.tagName).toBe("BDI");
    expect(value).toHaveAttribute("dir", "ltr");
  });
});

describe("SongTable.svelte — title column width (#3449)", () => {
  const titleTrack = () =>
    renderTable([{ key: "1", song: baseSong }]).container.querySelector<HTMLElement>(
      "[data-song-row]",
    )!.style.gridTemplateColumns;

  beforeEach(() => {
    delete collectionStore.columnWidths.title;
  });
  afterEach(() => {
    delete collectionStore.columnWidths.title;
  });

  it("keeps a minimum width so the cover is never cut off", () => {
    expect(titleTrack()).toContain("minmax(120px, 2fr)");
  });

  it("applies the minimum to a narrower width saved by the user", () => {
    collectionStore.columnWidths.title = 40;

    const columns = titleTrack();
    expect(columns).toContain("120px");
    expect(columns).not.toContain("40px");
  });
});
