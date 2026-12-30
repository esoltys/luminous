import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, within } from "@testing-library/svelte";
import PlaylistView from "./PlaylistView.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { devicesStore } from "../stores/devices.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { playerStore } from "../stores/player.svelte";
import { radioStore } from "../stores/radio.svelte";
import { toastStore } from "../stores/toast.svelte";
import { invoke } from "@tauri-apps/api/core";
import { tick } from "svelte";
import { stationForPlaylistItem } from "../utils/radioColumns";
import type { ConnectedDevice, Playlist, PlaylistItem, PlaylistSizeFit, Song } from "../types";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

/** What `get_playlist_size_fit` answers; every other command answers a list. */
let fitAnswer: PlaylistSizeFit | null = null;
const answerCommands = async (cmd: string) => (cmd === "get_playlist_size_fit" ? fitAnswer : []);

/** Size limit lives in the overflow menu, not the header. */
async function openSizeLimit(getByRole: (role: string, opts?: object) => HTMLElement) {
  await fireEvent.click(getByRole("button", { name: "More actions" }));
  await fireEvent.click(getByRole("menuitem", { name: /^Size limit/ }));
}

describe("PlaylistView.svelte", () => {
  const mockPlaylist: Playlist = {
    id: 1,
    name: "My playlist",
    track_count: 3,
    created: 1700000000,
    updated: 1700000000,
    dynamic_enabled: false,
    is_queue: false,
    kind: "custom",
  };

  const mockTracks: PlaylistItem[] = [
    {
      id: 10,
      playlist_id: 1,
      position: 0,
      item_type: "song",
      uuid: "uuid-1",
      song: {
        id: 101,
        source: "local_file",
        filetype: "MP3",
        path: "/music/track1.mp3",
        title: "Track One",
        artist: "Artist A",
        album: "Album A",
        album_artist: "Artist A",
        genre: "Rock",
        track: 1,
        disc: 1,
        year: 2021,
        compilation: false,
        length_nanosec: 180_000_000_000,
        beginning_nanosec: 0,
        end_nanosec: 180_000_000_000,
        rating: 4,
        playcount: 5,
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
      },
    },
    {
      id: 11,
      playlist_id: 1,
      position: 1,
      item_type: "song",
      uuid: "uuid-2",
      song: {
        id: 102,
        source: "local_file",
        filetype: "MP3",
        path: "/music/track2.mp3",
        title: "Track Two",
        artist: "Artist B",
        album: "Album B",
        album_artist: "Artist B",
        genre: "Pop",
        track: 2,
        disc: 1,
        year: 2022,
        compilation: false,
        length_nanosec: 200_000_000_000,
        beginning_nanosec: 0,
        end_nanosec: 200_000_000_000,
        rating: 5,
        playcount: 10,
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
      },
    },
    {
      id: 12,
      playlist_id: 1,
      position: 2,
      item_type: "song",
      uuid: "uuid-3",
      song: {
        id: 103,
        source: "local_file",
        filetype: "MP3",
        path: "/music/track3.mp3",
        title: "Track Three",
        artist: "Artist C",
        album: "Album C",
        album_artist: "Artist C",
        genre: "Jazz",
        track: 3,
        disc: 1,
        year: 2020,
        compilation: false,
        length_nanosec: 150_000_000_000,
        beginning_nanosec: 0,
        end_nanosec: 150_000_000_000,
        rating: 3,
        playcount: 2,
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
      },
    },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.searchQuery = "";
    playlistsStore.playlists = [mockPlaylist];
    playlistsStore.activePlaylistId = 1;
    playlistsStore.activePlaylistTracks = [...mockTracks];
    fitAnswer = null;
    vi.mocked(invoke).mockImplementation(answerCommands);
  });

  it("renders playlist tracks", () => {
    const { getByText } = render(PlaylistView);
    expect(getByText("My playlist")).toBeInTheDocument();
    expect(getByText("Track One")).toBeInTheDocument();
    expect(getByText("Track Two")).toBeInTheDocument();
    expect(getByText("Track Three")).toBeInTheDocument();
  });

  it("scrolls only the song table, so the header and column headings stay put (#2273)", () => {
    const { getByTestId, getByText } = render(PlaylistView);
    const scroller = getByTestId("playlist-song-scroll");
    expect(scroller).toContainElement(getByText("Track One"));
    expect(scroller).not.toContainElement(getByTestId("playlist-header"));
    expect(getByTestId("playlist-header")).toContainElement(getByText("My playlist"));
  });

  it("offers a rename affordance for a regular playlist", () => {
    const { getAllByTitle } = render(PlaylistView);
    expect(getAllByTitle("Rename playlist").length).toBeGreaterThan(0);
  });

  it("hides the rename affordance for the queue", () => {
    playlistsStore.playlists = [{ ...mockPlaylist, name: "Queue", is_queue: true, kind: "queue" }];
    const { queryByTitle } = render(PlaylistView);
    expect(queryByTitle("Rename playlist")).toBeNull();
  });

  describe("Auto continue (#1235)", () => {
    const queue: Playlist = { ...mockPlaylist, name: "Queue", is_queue: true, kind: "queue" };
    const AUTO = '{"autoContinue":true}';

    beforeEach(() => {
      playerStore.autoContinue = false;
    });

    it("offers the toggle only on the Queue", () => {
      const { queryByRole, unmount } = render(PlaylistView);
      expect(queryByRole("button", { name: "Auto continue" })).toBeNull();
      unmount();

      playlistsStore.playlists = [queue];
      const { getByRole } = render(PlaylistView);
      const offToggle = getByRole("button", { name: "Auto continue" });
      expect(offToggle).toHaveAttribute("aria-pressed", "false");
      expect(offToggle).toHaveAttribute("title", "Auto continue: Off");
    });

    it("reflects the backend's state and asks it to flip", async () => {
      playlistsStore.playlists = [queue];
      playerStore.autoContinue = true;
      const { getByRole } = render(PlaylistView);
      const toggle = getByRole("button", { name: "Auto continue" });
      expect(toggle).toHaveAttribute("aria-pressed", "true");
      expect(toggle).toHaveAttribute("title", "Auto continue: On");

      await fireEvent.click(toggle);
      expect(invoke).toHaveBeenCalledWith("set_auto_continue", { enabled: false });
    });

    it("draws a divider above the songs Auto continue added", () => {
      playlistsStore.playlists = [queue];
      playlistsStore.activePlaylistTracks = [
        mockTracks[0],
        { ...mockTracks[1], additional_metadata: AUTO },
        { ...mockTracks[2], additional_metadata: AUTO },
      ];
      const { getAllByRole } = render(PlaylistView);
      const dividers = getAllByRole("separator", { name: "Auto continue" });
      expect(dividers).toHaveLength(1);
      expect(dividers[0].nextElementSibling).toHaveTextContent("Track Two");
    });

    it("drops the divider when the Queue is sorted, since the added songs are no longer a run", async () => {
      playlistsStore.playlists = [queue];
      playlistsStore.activePlaylistTracks = [
        mockTracks[0],
        { ...mockTracks[1], additional_metadata: AUTO },
      ];
      const { getByText, queryByRole } = render(PlaylistView);
      await fireEvent.click(getByText("Title").closest("button")!);
      expect(queryByRole("separator", { name: "Auto continue" })).toBeNull();
    });
  });

  it("handles pointer-based drag reordering of playlist items", async () => {
    // Tauri's dragDropEnabled window option blocks native HTML5 drag events, so reordering
    // is implemented with pointer events instead (see SongTable.svelte handleRowPointerDown).
    const reorderSpy = vi.spyOn(playlistsStore, "moveItems").mockResolvedValue();
    const { getByText } = render(PlaylistView);

    const rowOne = getByText("Track One").closest("[data-song-row]")! as HTMLElement;
    const rowThree = getByText("Track Three").closest("[data-song-row]")! as HTMLElement;

    document.elementFromPoint = vi.fn().mockReturnValue(rowThree);

    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    // Move past the drag threshold so it registers as a drag rather than a click.
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 20 });
    await fireEvent.pointerUp(window);

    // Dropped on a row below it, so it lands after Track Three: at the end.
    expect(reorderSpy).toHaveBeenCalledWith(1, ["uuid-1"], null);
  });

  it("drops a song dragged upward in front of the row it lands on", async () => {
    const moveSpy = vi.spyOn(playlistsStore, "moveItems").mockResolvedValue();
    const { getByText } = render(PlaylistView);
    const rowThree = getByText("Track Three").closest("[data-song-row]")! as HTMLElement;
    const rowTwo = getByText("Track Two").closest("[data-song-row]")! as HTMLElement;
    document.elementFromPoint = vi.fn().mockReturnValue(rowTwo);

    await fireEvent.pointerDown(rowThree, { button: 0, clientX: 0, clientY: 20 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 0 });
    await fireEvent.pointerUp(window);

    expect(moveSpy).toHaveBeenCalledWith(1, ["uuid-3"], "uuid-2");
  });

  it("doesn't drag rows while searching, since hidden songs have no drop position", async () => {
    collectionStore.searchQuery = "Track";
    const moveSpy = vi.spyOn(playlistsStore, "moveItems").mockResolvedValue();
    const { getByText } = render(PlaylistView);
    const rowOne = getByText("Track One").closest("[data-song-row]")! as HTMLElement;
    document.elementFromPoint = vi
      .fn()
      .mockReturnValue(getByText("Track Three").closest("[data-song-row]"));

    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 20 });
    await fireEvent.pointerUp(window);

    expect(moveSpy).not.toHaveBeenCalled();
  });

  describe("sorting a playlist (#344)", () => {
    it("asks the backend to sort and shows its order as given", async () => {
      const setSortSpy = vi.spyOn(playlistsStore, "setSort").mockResolvedValue();
      const { getByText, getAllByRole } = render(PlaylistView);
      await fireEvent.click(getByText("Title").closest("button")!);
      expect(setSortSpy).toHaveBeenCalledWith(1, "title", true);

      // A playlist sorted by rating, descending: the rows keep the backend's order.
      playlistsStore.playlists = [{ ...mockPlaylist, sort_field: "rating", sort_asc: false }];
      playlistsStore.activePlaylistTracks = [mockTracks[2], mockTracks[0], mockTracks[1]];
      await Promise.resolve();
      const titles = getAllByRole("row")
        .slice(1)
        .map((r) => r.textContent);
      expect(titles[0]).toContain("Track Three");
      expect(titles[2]).toContain("Track Two");
    });

    it("returns a sorted playlist to manual order from the # header", async () => {
      playlistsStore.playlists = [{ ...mockPlaylist, sort_field: "title", sort_asc: true }];
      const setSortSpy = vi.spyOn(playlistsStore, "setSort").mockResolvedValue();
      const { getAllByRole } = render(PlaylistView);
      const header = getAllByRole("row")[0];
      await fireEvent.click(header.querySelector("button")!);
      expect(setSortSpy).toHaveBeenCalledWith(1, null, true);
    });
  });

  describe("size limit (#344)", () => {
    const fit: PlaylistSizeFit = {
      limit_bytes: 16_000_000_000,
      break_index: 2,
      fit_songs: 2,
      fit_bytes: 12_400_000_000,
      total_bytes: 20_000_000_000,
      order: ["uuid-1", "uuid-2", "uuid-3"],
      device_id: null,
      device_name: null,
    };

    beforeEach(() => {
      playlistsStore.playlists = [{ ...mockPlaylist, size_limit_bytes: fit.limit_bytes }];
      fitAnswer = fit;
    });

    it("draws a page break above the first song that doesn't fit, and dims nothing", async () => {
      const { findByRole, getByRole, getByText } = render(PlaylistView);
      const brk = await findByRole("separator", {
        name: "16 GB limit · 2 songs above fit · 7.6 GB below",
      });
      expect(brk).toHaveAttribute("data-divider-variant", "break");
      expect(brk.nextElementSibling).toHaveTextContent("Track Three");
      expect(getByText("Track Three").closest("[data-song-row]")!.className).not.toContain(
        "opacity-50",
      );
      expect(getByText("12.4 GB of 16 GB used")).toBeInTheDocument();
    });

    it("keeps the break between the visible rows while searching", async () => {
      collectionStore.searchQuery = "Track T";
      const { findByRole } = render(PlaylistView);
      const brk = await findByRole("separator", { name: /16 GB limit/ });
      expect(brk.nextElementSibling).toHaveTextContent("Track Three");
    });

    it("hides the break while the shown order isn't the one the fit was computed for", async () => {
      playlistsStore.activePlaylistTracks = [mockTracks[1], mockTracks[0], mockTracks[2]];
      const { findByText, queryByRole } = render(PlaylistView);
      await findByText("Measuring sizes…");
      expect(queryByRole("separator", { name: /16 GB limit/ })).toBeNull();
    });

    it("draws no break when every song fits", async () => {
      fitAnswer = { ...fit, break_index: 3, fit_songs: 3 };
      const { findByText, queryByRole } = render(PlaylistView);
      await findByText("12.4 GB of 16 GB used");
      expect(queryByRole("separator", { name: /16 GB limit/ })).toBeNull();
    });

    it("sets and removes the limit from the popover", async () => {
      const setLimitSpy = vi.spyOn(playlistsStore, "setSizeLimit").mockResolvedValue();
      const { getByRole } = render(PlaylistView);
      await openSizeLimit(getByRole);
      const dialog = getByRole("dialog", { name: "Size limit" });
      expect(within(dialog).getByRole("radio", { name: "16 GB" })).toHaveAttribute(
        "aria-checked",
        "true",
      );

      await fireEvent.click(within(dialog).getByRole("radio", { name: "2 GB" }));
      expect(setLimitSpy).toHaveBeenCalledWith(1, 2_000_000_000, null);

      await openSizeLimit(getByRole);
      await fireEvent.click(getByRole("button", { name: "Remove limit" }));
      expect(setLimitSpy).toHaveBeenLastCalledWith(1, null, null);
    });

    it("sets a typed size in the chosen unit", async () => {
      playlistsStore.playlists = [mockPlaylist];
      const setLimitSpy = vi.spyOn(playlistsStore, "setSizeLimit").mockResolvedValue();
      const { getByRole, getByPlaceholderText } = render(PlaylistView);
      await openSizeLimit(getByRole);
      await fireEvent.input(getByPlaceholderText("Custom size"), { target: { value: "1.5" } });
      await fireEvent.click(getByRole("button", { name: "Set" }));
      expect(setLimitSpy).toHaveBeenCalledWith(1, 1_500_000_000, null);
    });

    it("names the device when the sizes are converted ones", async () => {
      playlistsStore.playlists = [
        { ...mockPlaylist, size_limit_bytes: fit.limit_bytes, size_limit_device: "vol-1" },
      ];
      fitAnswer = { ...fit, device_id: "vol-1", device_name: "HiBy R1" };
      const { findByText } = render(PlaylistView);
      expect(await findByText("12.4 GB of 16 GB used on HiBy R1")).toBeInTheDocument();
    });

    it("says the sizes are being measured until the answer arrives", () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) =>
        cmd === "get_playlist_size_fit" ? new Promise(() => {}) : [],
      );
      const { getByText } = render(PlaylistView);
      expect(getByText("Measuring sizes…")).toBeInTheDocument();
    });

    it("shows no answer for another limit than the one set", async () => {
      fitAnswer = { ...fit, limit_bytes: 8_000_000_000 };
      const { findByText, queryByRole } = render(PlaylistView);
      await findByText("Measuring sizes…");
      expect(queryByRole("separator", { name: /limit/ })).toBeNull();
    });

    it("re-measures for a connected device picked in the popover", async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_connected_devices")
          return [{ id: "vol-1", defaultName: "HiBy R1", profile: { nickname: null } }];
        return answerCommands(cmd);
      });
      const setLimitSpy = vi.spyOn(playlistsStore, "setSizeLimit").mockResolvedValue();
      const { getByRole, findByRole } = render(PlaylistView);
      await openSizeLimit(getByRole);
      await findByRole("option", { name: "HiBy R1" });
      await fireEvent.change(getByRole("combobox", { name: "Count sizes for" }), {
        target: { value: "vol-1" },
      });
      expect(setLimitSpy).toHaveBeenCalledWith(1, 16_000_000_000, "vol-1");
    });

    it("offers no limit on the Queue", async () => {
      playlistsStore.playlists = [
        { ...mockPlaylist, name: "Queue", is_queue: true, kind: "queue" },
      ];
      const { getByRole, queryByRole } = render(PlaylistView);
      await fireEvent.click(getByRole("button", { name: "More actions" }));
      expect(queryByRole("menuitem", { name: /^Size limit/ })).toBeNull();
    });
  });

  it("does not reorder when pointer movement stays below the drag threshold", async () => {
    const reorderSpy = vi.spyOn(playlistsStore, "moveItems").mockResolvedValue();
    const { getByText } = render(PlaylistView);

    const rowOne = getByText("Track One").closest("[data-song-row]")! as HTMLElement;
    const rowThree = getByText("Track Three").closest("[data-song-row]")! as HTMLElement;

    const elementFromPointMock = vi.fn().mockReturnValue(rowThree);
    document.elementFromPoint = elementFromPointMock;

    await fireEvent.pointerDown(rowOne, { button: 0, clientX: 0, clientY: 0 });
    await fireEvent.pointerMove(window, { clientX: 0, clientY: 1 });
    await fireEvent.pointerUp(window);

    expect(elementFromPointMock).not.toHaveBeenCalled();
    expect(reorderSpy).not.toHaveBeenCalled();
  });

  it("navigates to the artist when clicking the Artist link instead of starting a row drag", async () => {
    // Regression test for #553: handleRowPointerDown used to call setPointerCapture
    // unconditionally on pointerdown, stealing subsequent pointer events from the
    // Artist/Album LinkButton and silently blocking its onclick navigation.
    // jsdom doesn't implement setPointerCapture at all, so stub it directly rather than
    // spying on a non-existent prototype method.
    const setPointerCaptureSpy = vi.fn();
    const originalSetPointerCapture = HTMLElement.prototype.setPointerCapture;
    HTMLElement.prototype.setPointerCapture = setPointerCaptureSpy;
    try {
      const viewArtistSpy = vi.spyOn(navigationStore, "viewArtist");
      const reorderSpy = vi.spyOn(playlistsStore, "moveItems").mockResolvedValue();
      const { getByText } = render(PlaylistView);

      const artistLink = getByText("Artist A").closest("button")!;

      await fireEvent.pointerDown(artistLink, { button: 0, clientX: 0, clientY: 0 });
      expect(setPointerCaptureSpy).not.toHaveBeenCalled();

      await fireEvent.click(artistLink);

      expect(viewArtistSpy).toHaveBeenCalledWith("Artist A");
      expect(reorderSpy).not.toHaveBeenCalled();
    } finally {
      HTMLElement.prototype.setPointerCapture = originalSetPointerCapture;
    }
  });

  it("triggers undo and redo from the overflow menu", async () => {
    const undoSpy = vi.spyOn(playlistsStore, "undo").mockResolvedValue();
    const redoSpy = vi.spyOn(playlistsStore, "redo").mockResolvedValue();
    const { getByText, getByTitle } = render(PlaylistView);

    const overflowBtn = getByTitle("More actions");
    await fireEvent.click(overflowBtn);

    expect(getByText("Undo")).toBeInTheDocument();
    expect(getByText("Redo")).toBeInTheDocument();

    const undoBtn = getByText("Undo").closest("button")!;
    await fireEvent.click(undoBtn);
    expect(undoSpy).toHaveBeenCalledWith(playlistsStore.activePlaylistId);

    // Reopen overflow menu for redo
    await fireEvent.click(overflowBtn);
    const redoBtn = getByText("Redo").closest("button")!;
    await fireEvent.click(redoBtn);
    expect(redoSpy).toHaveBeenCalledWith(playlistsStore.activePlaylistId);
  });

  it("filters tracks using collectionStore.searchQuery and displays empty state when nothing matches", async () => {
    collectionStore.searchQuery = "Track One";
    const { getByText, queryByText } = render(PlaylistView);

    expect(getByText("Track One")).toBeInTheDocument();
    expect(queryByText("Track Two")).not.toBeInTheDocument();
    expect(queryByText("Track Three")).not.toBeInTheDocument();
  });

  it("detects duplicate tracks and triggers deduplication", async () => {
    playlistsStore.activePlaylistTracks = [
      ...mockTracks,
      {
        id: 13,
        playlist_id: 1,
        position: 3,
        item_type: "song",
        uuid: "uuid-4-dup",
        song: { ...mockTracks[0].song! },
      },
    ];

    const dedupeSpy = vi.spyOn(playlistsStore, "deduplicatePlaylist");
    const { getByText, getByTitle } = render(PlaylistView);

    const overflowBtn = getByTitle("More actions");
    await fireEvent.click(overflowBtn);

    expect(getByText(/Remove 1 duplicate/)).toBeInTheDocument();
    const btn = getByText(/Remove 1 duplicate/).closest("button")!;
    await fireEvent.click(btn);

    expect(dedupeSpy).toHaveBeenCalledWith(1);
  });

  describe("songs no longer in the library", () => {
    // What the backend sends for an item whose library song was deleted: a
    // snapshot with no song id (see `get_playlist_tracks_from_conn`).
    const missing: PlaylistItem = {
      id: 14,
      playlist_id: 1,
      position: 3,
      item_type: "song",
      uuid: "uuid-missing",
      song: { ...mockTracks[0].song!, id: 0, title: "Gone Song", unavailable: true },
    };
    // A library song whose file is missing on disk: unavailable, but still linked.
    const fileMissing: PlaylistItem = {
      ...missing,
      uuid: "uuid-file-missing",
      song: { ...mockTracks[1].song!, unavailable: true },
    };

    it("explains the row and offers to relink only songs that left the library", async () => {
      playlistsStore.activePlaylistTracks = [...mockTracks, missing, fileMissing];
      const { getByText, getByTitle, getAllByTitle, queryByText } = render(PlaylistView);

      const titled = (tip: string) =>
        getAllByTitle(tip)
          .map((el) => el.textContent)
          .join(" ");
      expect(
        titled("Song is no longer in your library. Relink it from the playlist menu."),
      ).toContain("Gone Song");
      expect(titled("File not found on disk")).toContain("Track Two");

      await fireEvent.click(getByTitle("More actions"));
      expect(getByText("Relink 1 unavailable")).toBeInTheDocument();
      expect(getByText("Remove 2 unavailable")).toBeInTheDocument();
      expect(queryByText("Relink 2 unavailable")).not.toBeInTheDocument();
    });

    it("asks the backend to relink and refetches the playlist when some were", async () => {
      playlistsStore.activePlaylistTracks = [...mockTracks, missing];
      vi.mocked(invoke).mockImplementation(async (cmd: string) =>
        cmd === "relink_missing_playlist_items" ? 1 : answerCommands(cmd),
      );
      const selectSpy = vi.spyOn(playlistsStore, "selectPlaylist").mockResolvedValue();
      const { getByText, getByTitle } = render(PlaylistView);

      await fireEvent.click(getByTitle("More actions"));
      await fireEvent.click(getByText("Relink 1 unavailable").closest("button")!);

      expect(invoke).toHaveBeenCalledWith("relink_missing_playlist_items", { playlistId: 1 });
      await vi.waitFor(() => expect(selectSpy).toHaveBeenCalledWith(1));
      selectSpy.mockRestore();
    });
  });

  it("handles multi-selection with Shift+Click and shows batch floating bar", async () => {
    const { getByText, queryByText } = render(PlaylistView);

    const rowOne = getByText("Track One").closest("[data-song-row]")!;
    const rowThree = getByText("Track Three").closest("[data-song-row]")!;

    await fireEvent.click(rowOne);
    await fireEvent.click(rowThree, { shiftKey: true });

    expect(getByText("3 selected")).toBeInTheDocument();

    const removeBtn = getByText("Remove selected").closest("button")!;
    const removeSpy = vi.spyOn(playlistsStore, "removeItemsFromPlaylist");
    await fireEvent.click(removeBtn);

    expect(removeSpy).toHaveBeenCalledWith(1, ["uuid-1", "uuid-2", "uuid-3"]);
  });

  it("opens context menu on right-click", async () => {
    const { getByText, getAllByText } = render(PlaylistView);
    const rowOne = getByText("Track One").closest("[data-song-row]")!;

    await fireEvent.contextMenu(rowOne);

    expect(getAllByText("Play selected").length).toBeGreaterThan(0);
    expect(getByText("Remove from playlist")).toBeInTheDocument();
  });

  it("sorts the Queue on the frontend by column header clicks and toggles direction", async () => {
    // The Queue's order is the playback order, so only its view sorts locally;
    // other playlists persist their sort in the backend (see "sorting a playlist").
    playlistsStore.playlists = [{ ...mockPlaylist, name: "Queue", is_queue: true, kind: "queue" }];
    const { getByText, getAllByRole } = render(PlaylistView);

    // Initial order: Track One, Track Two, Track Three
    let rows = getAllByRole("row").slice(1); // Exclude header row
    expect(rows[0]).toHaveTextContent("Track One");
    expect(rows[1]).toHaveTextContent("Track Two");
    expect(rows[2]).toHaveTextContent("Track Three");

    // Click "Title" column header to sort alphabetically by title
    const titleHeaderBtn = getByText("Title").closest("button")!;
    await fireEvent.click(titleHeaderBtn);

    rows = getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("Track One");
    expect(rows[1]).toHaveTextContent("Track Three");
    expect(rows[2]).toHaveTextContent("Track Two");

    // Click "Title" header again to toggle to descending order
    await fireEvent.click(titleHeaderBtn);

    rows = getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("Track Two");
    expect(rows[1]).toHaveTextContent("Track Three");
    expect(rows[2]).toHaveTextContent("Track One");

    // Click "Artist" header to sort by artist
    const artistHeaderBtn = getByText("Artist").closest("button")!;
    await fireEvent.click(artistHeaderBtn);

    rows = getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("Artist A");
    expect(rows[1]).toHaveTextContent("Artist B");
    expect(rows[2]).toHaveTextContent("Artist C");
  });

  it("renders genre chips on their own line and cover stack in top-right for custom playlist", () => {
    // Ensure at least one track has artwork so topAlbums is populated
    playlistsStore.activePlaylistTracks = [
      {
        ...mockTracks[0],
        song: { ...mockTracks[0].song!, art_manual: "/covers/album-a.jpg" },
      },
      mockTracks[1],
      mockTracks[2],
    ];

    const { getByText, getByTitle } = render(PlaylistView);

    // Genre chips should be rendered
    const rockChip = getByTitle("Browse Rock");
    expect(rockChip).toBeInTheDocument();
    expect(getByTitle("Browse Pop")).toBeInTheDocument();
    expect(getByTitle("Browse Jazz")).toBeInTheDocument();

    // Verify genre container is distinct from the metadata container with songs count
    const genreContainer = rockChip.closest("div.flex.flex-wrap.gap-1");
    expect(genreContainer).not.toBeNull();

    const songsText = getByText("3 songs");
    expect(songsText).toBeInTheDocument();
    expect(genreContainer?.contains(songsText)).toBe(false);

    const metadataRow = songsText.closest("div.flex.flex-wrap.items-center");
    expect(metadataRow).not.toBeNull();
    expect(metadataRow?.firstElementChild).toBe(songsText);

    // Cover mosaic should expand to fill spare header width, end-aligned at h-36 (#2753)
    const mosaic = document.querySelector(".h-36.flex-1.justify-end");
    expect(mosaic).not.toBeNull();
    expect(mosaic?.parentElement).toHaveClass("flex-1", "justify-end");
    expect(mosaic?.parentElement).not.toHaveClass("self-stretch");
  });

  it.each(["History", "Favourites", "Recently added"])(
    "shows genre chips for a custom playlist named %s (#2327)",
    (name) => {
      playlistsStore.playlists = [{ ...mockPlaylist, name }];

      const { getByTitle } = render(PlaylistView);

      expect(getByTitle("Browse Rock")).toBeInTheDocument();
    },
  );

  it("synchronizes activePlaylist from navigationStore.selectedPlaylistId when mounted with mismatched activePlaylistId", () => {
    const queuePlaylist: Playlist = {
      id: 99,
      name: "Queue",
      track_count: 0,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      is_queue: true,
      kind: "queue",
    };
    playlistsStore.playlists = [queuePlaylist, mockPlaylist];
    playlistsStore.activePlaylistId = 99; // Queue was previously active
    navigationStore.selectedPlaylistId = 1; // Custom playlist is selected in navigation

    const { getByText } = render(PlaylistView);
    expect(getByText("My playlist")).toBeInTheDocument();
  });

  describe("header layout", () => {
    it("offers only Play, Pin and Share as header actions — no Shuffle", () => {
      const { getByRole, queryByRole } = render(PlaylistView);
      expect(getByRole("button", { name: "Play" })).toBeInTheDocument();
      expect(queryByRole("button", { name: /Shuffle/ })).toBeNull();
      expect(queryByRole("button", { name: "Size limit" })).toBeNull();
      expect(queryByRole("button", { name: "Make active" })).toBeNull();
    });

    it("shows the current size limit on the Size limit menu item", async () => {
      const { getByRole, unmount } = render(PlaylistView);
      await fireEvent.click(getByRole("button", { name: "More actions" }));
      expect(getByRole("menuitem", { name: "Size limit: not set" })).toBeInTheDocument();
      unmount();

      playlistsStore.playlists = [{ ...mockPlaylist, size_limit_bytes: 2_000_000_000 }];
      const limited = render(PlaylistView);
      await fireEvent.click(limited.getByRole("button", { name: "More actions" }));
      expect(limited.getByRole("menuitem", { name: "Size limit: 2 GB" })).toBeInTheDocument();
    });

    it("keeps Make Active in the overflow menu", async () => {
      const { getByRole } = render(PlaylistView);
      await fireEvent.click(getByRole("button", { name: "More actions" }));
      expect(getByRole("menuitem", { name: "Make active" })).toBeInTheDocument();
    });

    it("puts genre chips between the header and the song table", () => {
      const { getByTitle, getByRole } = render(PlaylistView);
      const chip = getByTitle("Browse Rock");
      const table = document.querySelector("[data-song-row]")!;
      const heading = getByRole("heading", { level: 1 });
      expect(heading.compareDocumentPosition(chip) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(chip.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });

    it("gives only smart playlists mode tabs, Refresh and Edit Smart Playlist", async () => {
      const { queryByRole, getByRole, unmount } = render(PlaylistView);
      expect(queryByRole("tablist")).toBeNull();
      await fireEvent.click(getByRole("button", { name: "More actions" }));
      expect(queryByRole("menuitem", { name: "Refresh playlist" })).toBeNull();
      unmount();

      playlistsStore.playlists = [
        {
          ...mockPlaylist,
          dynamic_enabled: true,
          dynamic_spec: "genre:rock",
          population_mode: "all",
          kind: "smart",
        },
      ];
      const smart = render(PlaylistView);
      expect(smart.getByRole("tab", { name: "Deep Cuts" })).toBeInTheDocument();
      await fireEvent.click(smart.getByRole("button", { name: "More actions" }));
      expect(smart.getByRole("menuitem", { name: "Edit smart playlist…" })).toBeInTheDocument();

      const refreshSpy = vi.spyOn(playlistsStore, "refreshAutoPlaylist").mockResolvedValue();
      await fireEvent.click(smart.getByRole("menuitem", { name: "Refresh playlist" }));
      expect(refreshSpy).toHaveBeenCalledWith(1);
    });

    it("changes a smart playlist's population mode from the tabs", async () => {
      playlistsStore.playlists = [
        {
          ...mockPlaylist,
          dynamic_enabled: true,
          dynamic_spec: "genre:rock",
          population_mode: "all",
          kind: "smart",
        },
      ];
      const modeSpy = vi.spyOn(playlistsStore, "setPlaylistPopulationMode").mockResolvedValue();
      const { getByRole } = render(PlaylistView);
      await fireEvent.click(getByRole("tab", { name: "Deep Cuts" }));
      expect(modeSpy).toHaveBeenCalledWith(1, "deep_cuts");
    });

    it("shows an error toast when changing a smart playlist's population mode fails", async () => {
      playlistsStore.playlists = [
        {
          ...mockPlaylist,
          dynamic_enabled: true,
          dynamic_spec: "genre:rock",
          population_mode: "all",
          kind: "smart",
        },
      ];
      const modeSpy = vi
        .spyOn(playlistsStore, "setPlaylistPopulationMode")
        .mockRejectedValue(new Error("db locked"));
      const toastErrorSpy = vi.spyOn(toastStore, "error");
      const consoleErrorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
      try {
        const { getByRole } = render(PlaylistView);
        await fireEvent.click(getByRole("tab", { name: "Deep Cuts" }));
        await vi.waitFor(() => {
          expect(toastErrorSpy).toHaveBeenCalledWith(
            "Couldn't change which songs play from this playlist.",
            "db locked",
            undefined,
          );
        });
      } finally {
        modeSpy.mockRestore();
        toastErrorSpy.mockRestore();
        consoleErrorSpy.mockRestore();
      }
    });

    it("shows an error toast and keeps the rename input open when renaming fails", async () => {
      playlistsStore.playlists = [{ ...mockPlaylist, name: "Roadtrip" }];
      const renameSpy = vi
        .spyOn(playlistsStore, "renamePlaylist")
        .mockRejectedValue(new Error("name taken"));
      const toastErrorSpy = vi.spyOn(toastStore, "error");
      const consoleErrorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
      try {
        const { getByRole } = render(PlaylistView);
        await fireEvent.click(getByRole("button", { name: "Rename playlist" }));
        const input = getByRole("textbox");
        await fireEvent.input(input, { target: { value: "New Name" } });
        await fireEvent.keyDown(input, { key: "Enter" });

        await vi.waitFor(() => {
          expect(toastErrorSpy).toHaveBeenCalledWith(
            "Couldn't rename the playlist.",
            "name taken",
            undefined,
          );
        });
        expect(input).toBeInTheDocument();
      } finally {
        renameSpy.mockRestore();
        toastErrorSpy.mockRestore();
        consoleErrorSpy.mockRestore();
      }
    });

    it("suffixes a smart playlist's title with its population mode, but not the stored name", () => {
      playlistsStore.playlists = [
        {
          ...mockPlaylist,
          dynamic_enabled: true,
          dynamic_spec: "genre:rock",
          population_mode: "deep_cuts",
          kind: "smart",
        },
      ];
      const { getByRole } = render(PlaylistView);
      expect(getByRole("heading", { level: 1 })).toHaveTextContent("My playlist Deep Cuts");
    });

    it("leaves a plain playlist's title bare", () => {
      const { getByRole } = render(PlaylistView);
      expect(getByRole("heading", { level: 1 })).toHaveTextContent(/^My playlist$/);
    });

    it("opens StationListModal with the backend-parsed station_list_spec for station lists", async () => {
      playlistsStore.playlists = [
        {
          ...mockPlaylist,
          name: "Jazz Radio",
          dynamic_enabled: true,
          dynamic_spec: "radio:tag=jazz;order=Votes;limit=0",
          kind: "station_list",
          station_list_spec: {
            tags: ["jazz"],
            country: null,
            lang: null,
            minBitrate: null,
            order: "votes",
            limit: 1,
          },
        },
      ];
      const { getByRole, getByDisplayValue, queryByRole } = render(PlaylistView);
      expect(queryByRole("tablist")).toBeNull();
      await fireEvent.click(getByRole("button", { name: "More actions" }));
      await fireEvent.click(getByRole("menuitem", { name: "Edit radio playlist…" }));
      expect(getByRole("dialog")).toBeInTheDocument();
      expect(getByDisplayValue("Jazz Radio")).toBeInTheDocument();
    });
  });

  describe("Queue-synced playlist playback (#2913)", () => {
    const queuePlaylist: Playlist = {
      id: 99,
      name: "Queue",
      track_count: 0,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      is_queue: true,
      kind: "queue",
    };

    beforeEach(() => {
      playlistsStore.playlists = [mockPlaylist, queuePlaylist];
      playlistsStore.activePlaylistId = mockPlaylist.id;
      navigationStore.selectedPlaylistId = mockPlaylist.id;
      playlistsStore.activePlaylistTracks = [...mockTracks];
    });

    it("replaces the Queue starting at the clicked row when playing a custom playlist row", async () => {
      const playSongsSpy = vi.spyOn(playerStore, "playSongs").mockResolvedValue();
      const playUuidSpy = vi.spyOn(playerStore, "playPlaylistItemByUuid").mockResolvedValue();
      try {
        const { getByText } = render(PlaylistView);
        await fireEvent.dblClick(getByText("Track Two"));

        expect(playUuidSpy).not.toHaveBeenCalled();
        expect(playSongsSpy).toHaveBeenCalledWith(
          [101, 102, 103],
          1,
          undefined,
          undefined,
          "My playlist",
        );
        expect(navigationStore.selectedPlaylistId).toBe(mockPlaylist.id);
      } finally {
        playSongsSpy.mockRestore();
        playUuidSpy.mockRestore();
      }
    });

    it("keeps UUID jumping in place when clicking a row inside the Queue", async () => {
      playlistsStore.activePlaylistId = queuePlaylist.id;
      navigationStore.selectedPlaylistId = queuePlaylist.id;
      playlistsStore.activePlaylistTracks = mockTracks.map((t) => ({
        ...t,
        playlist_id: queuePlaylist.id,
      }));
      const playSongsSpy = vi.spyOn(playerStore, "playSongs").mockResolvedValue();
      const playUuidSpy = vi.spyOn(playerStore, "playPlaylistItemByUuid").mockResolvedValue();
      try {
        const { getByText } = render(PlaylistView);
        await fireEvent.dblClick(getByText("Track Two"));

        expect(playSongsSpy).not.toHaveBeenCalled();
        expect(playUuidSpy).toHaveBeenCalledWith(queuePlaylist.id, "uuid-2");
      } finally {
        playSongsSpy.mockRestore();
        playUuidSpy.mockRestore();
      }
    });

    it("replaces the Queue with only the selected tracks on Play Selected", async () => {
      const playSongsSpy = vi.spyOn(playerStore, "playSongs").mockResolvedValue();
      try {
        const { getByText } = render(PlaylistView);
        const rowTwo = getByText("Track Two").closest("[data-song-row]")!;
        await fireEvent.click(rowTwo);
        const playBtn = getByText("Play selected").closest("button")!;
        await fireEvent.click(playBtn);

        expect(playSongsSpy).toHaveBeenCalledWith([102], 0, undefined, undefined, "My playlist");
      } finally {
        playSongsSpy.mockRestore();
      }
    });

    it("leaves songs on a disconnected drive out of what it plays", async () => {
      playlistsStore.activePlaylistTracks = [
        { ...mockTracks[0], song: { ...mockTracks[0].song!, path: "/usb/track1.mp3" } },
        ...mockTracks.slice(1),
      ];
      collectionStore.directories = [{ id: 1, path: "/usb", is_available: false }];
      const playSongsSpy = vi.spyOn(playerStore, "playSongs").mockResolvedValue();
      try {
        const { getByText } = render(PlaylistView);
        await fireEvent.dblClick(getByText("Track Two"));

        expect(playSongsSpy).toHaveBeenCalledWith(
          [102, 103],
          0,
          undefined,
          undefined,
          "My playlist",
        );
      } finally {
        collectionStore.directories = [];
        playSongsSpy.mockRestore();
      }
    });

    it("includes Add to queue and Add to device in overflow menu for custom playlists, not Queue", async () => {
      devicesStore.devices = [
        { id: "dev1", defaultName: "Walkman", profile: {} } as ConnectedDevice,
      ];
      vi.spyOn(devicesStore, "refreshSyncState").mockResolvedValue(null);
      try {
        const custom = render(PlaylistView);
        await fireEvent.click(custom.getByRole("button", { name: "More actions" }));
        expect(custom.getByRole("menuitem", { name: "Add to queue" })).toBeInTheDocument();
        expect(custom.queryByText(/Walkman/)).not.toBeNull();
        custom.unmount();

        playlistsStore.activePlaylistId = queuePlaylist.id;
        navigationStore.selectedPlaylistId = queuePlaylist.id;
        playlistsStore.activePlaylistTracks = mockTracks.map((t) => ({
          ...t,
          playlist_id: queuePlaylist.id,
        }));
        const queue = render(PlaylistView);
        await fireEvent.click(queue.getByRole("button", { name: "More actions" }));
        expect(queue.queryByRole("menuitem", { name: "Add to queue" })).toBeNull();
        expect(queue.queryByText(/Walkman/)).toBeNull();
      } finally {
        devicesStore.devices = [];
        vi.restoreAllMocks();
      }
    });
  });

  it("keeps the scroll request until the queue's own tracks have loaded", async () => {
    const queue: Playlist = {
      ...mockPlaylist,
      id: 2,
      name: "Queue",
      is_queue: true,
      kind: "queue",
    };
    playlistsStore.playlists = [mockPlaylist, queue];
    playlistsStore.activePlaylistId = 2;
    navigationStore.selectedPlaylistId = 2;
    // Still the previous playlist's rows.
    playlistsStore.activePlaylistTracks = mockTracks;
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_playlist_tracks" ? new Promise(() => {}) : answerCommands(cmd),
    );
    navigationStore.pendingScrollToCurrentSong = true;

    render(PlaylistView);
    await tick();
    expect(navigationStore.pendingScrollToCurrentSong).toBe(true);

    playlistsStore.activePlaylistTracks = mockTracks.map((t) => ({ ...t, playlist_id: 2 }));
    await tick();
    expect(navigationStore.pendingScrollToCurrentSong).toBe(false);
    vi.mocked(invoke).mockImplementation(answerCommands);
  });
});

describe("PlaylistView.svelte - deleting a playlist (#2983)", () => {
  async function deleteOpenPlaylist(kind: Playlist["kind"]) {
    const playlist: Playlist = {
      id: 7,
      name: "Doomed",
      track_count: 0,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      is_queue: false,
      kind,
    };
    let deleted = false;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "delete_playlist") deleted = true;
      if (cmd === "get_playlists") return deleted ? [] : [playlist];
      return cmd === "get_playlist_size_fit" ? null : [];
    });
    playlistsStore.playlists = [playlist];
    navigationStore.viewPlaylist(playlist.id);

    const { getByRole, getAllByRole } = render(PlaylistView);
    await fireEvent.click(getByRole("button", { name: "More actions" }));
    await fireEvent.click(getByRole("menuitem", { name: /^Delete/ }));
    await fireEvent.click(getAllByRole("button", { name: "Delete" }).at(-1)!);
    await vi.waitFor(() => expect(navigationStore.selectedPlaylistId).toBeNull());
  }

  it("returns to My Radio after deleting a station list", async () => {
    radioStore.subView = "discover";
    await deleteOpenPlaylist("station_list");
    expect(navigationStore.activeTab).toBe("radio");
    expect(radioStore.subView).toBe("my_stations");
  });

  it("stays on Playlists after deleting any other playlist", async () => {
    await deleteOpenPlaylist("custom");
    expect(navigationStore.activeTab).toBe("playlists");
  });
});

describe("PlaylistView.svelte - offline stations in a station list (#2978)", () => {
  it("follows each song's availability in both directions, whatever the directory cached", async () => {
    const playlist: Playlist = {
      id: 9,
      name: "Stations",
      track_count: 2,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      is_queue: false,
      kind: "station_list",
    };
    const names = ["Alpha FM", "Beta FM"];
    // The directory lookup says every station is offline; it is never refetched.
    vi.spyOn(radioStore, "getStationsByUuids").mockResolvedValue(
      names.map((name, i) => ({
        ...stationForPlaylistItem(stationItem(i, name), `station-${i}`, undefined, false),
        country: "Directoryland",
        unavailable: true,
      })),
    );
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_playlists") return [playlist];
      if (cmd === "get_playlist_tracks") return names.map((name, i) => stationItem(i, name));
      return cmd === "get_playlist_size_fit" ? null : [];
    });
    playlistsStore.playlists = [playlist];
    playlistsStore.activePlaylistId = playlist.id;
    playlistsStore.activePlaylistTracks = names.map((name, i) => stationItem(i, name));
    navigationStore.viewPlaylist(playlist.id);

    const { findAllByText, getByText } = render(PlaylistView);
    await findAllByText("Directoryland");
    const crossedOut = () =>
      names.filter((name) => getByText(name).classList.contains("line-through"));
    expect(crossedOut()).toEqual([]);

    const setUnavailable = async (index: number, unavailable: boolean) => {
      playlistsStore.activePlaylistTracks[index].song!.unavailable = unavailable;
      await tick();
    };
    await setUnavailable(0, true);
    expect(crossedOut()).toEqual(["Alpha FM"]);
    await setUnavailable(1, true);
    expect(crossedOut()).toEqual(["Alpha FM", "Beta FM"]);
    await setUnavailable(0, false);
    expect(crossedOut()).toEqual(["Beta FM"]);
    vi.restoreAllMocks();
  });

  function stationItem(index: number, name: string): PlaylistItem {
    return {
      id: 50 + index,
      playlist_id: 9,
      position: index,
      item_type: "song",
      uuid: `item-${index}`,
      song: {
        id: 500 + index,
        source: "radio_browser",
        filetype: "Stream",
        path: `radio://station-${index}`,
        title: name,
        unavailable: false,
        isLive: true,
      } as unknown as Song,
    };
  }
});

describe("PlaylistView.svelte - a linked file in a Flatpak (#2972)", () => {
  it("shows the host location in the conflict banner's tooltip", async () => {
    const playlist: Playlist = {
      id: 8,
      name: "Linked",
      track_count: 0,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      is_queue: false,
      kind: "custom",
      source_path: "/run/user/1000/doc/c3d4/Lists/linked.m3u",
      source_conflict: true,
    };
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "resolve_display_path") return "/home/emma/Lists";
      if (cmd === "get_playlists") return [playlist];
      return cmd === "get_playlist_size_fit" ? null : [];
    });
    playlistsStore.playlists = [playlist];
    navigationStore.viewPlaylist(playlist.id);

    const { findByTitle } = render(PlaylistView);

    expect(await findByTitle("/home/emma/Lists/linked.m3u")).toBeInTheDocument();
  });
});
