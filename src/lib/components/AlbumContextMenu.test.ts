import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import AlbumContextMenu from "./AlbumContextMenu.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { picardStore } from "../stores/picard.svelte";
import { prefs } from "../stores/prefs.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { toastStore } from "../stores/toast.svelte";

describe("AlbumContextMenu.svelte - View in Files", () => {
  const target = {
    source: { kind: "folder", id: 1 },
    path: ["Katatonia", "2006 - The Great Cold Distance"],
    selectedName: null,
    exact: true,
  };

  function locateReturns(result: unknown) {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "locate_album_in_files" ? result : null,
    );
  }

  it("opens the album's folder in Files, looked up by title", async () => {
    locateReturns(target);
    const openInFiles = vi.spyOn(navigationStore, "openInFiles").mockImplementation(() => {});
    const onClose = vi.fn();
    render(AlbumContextMenu, {
      x: 0,
      y: 0,
      albumName: "The Great Cold Distance",
      artistName: "Katatonia",
      onPlay: () => {},
      onClose,
    });

    await fireEvent.click(await screen.findByText("View in Files"));
    expect(invoke).toHaveBeenCalledWith("locate_album_in_files", {
      album: "The Great Cold Distance",
    });
    expect(openInFiles).toHaveBeenCalledWith(target);
    expect(onClose).toHaveBeenCalled();
    openInFiles.mockRestore();
  });

  it("is hidden for an album with no place in Files", async () => {
    locateReturns(null);
    render(AlbumContextMenu, {
      x: 0,
      y: 0,
      albumName: "Live Radio",
      onPlay: () => {},
      onClose: () => {},
    });
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("locate_album_in_files", { album: "Live Radio" }),
    );
    expect(screen.queryByText("View in Files")).not.toBeInTheDocument();
  });
});

describe("AlbumContextMenu.svelte - rating", () => {
  const baseProps = { x: 0, y: 0, albumName: "Fake Nudes", onPlay: () => {}, onClose: () => {} };

  it("rates the album through set_album_rating and keeps the menu open", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "set_album_rating" ? 4 : null,
    );
    const onClose = vi.fn();
    render(AlbumContextMenu, { ...baseProps, rating: -1, onClose });
    expect(await screen.findByText("Rating")).toBeInTheDocument();

    await fireEvent.click(await screen.findByLabelText("Rate 4 of 5"));

    expect(invoke).toHaveBeenCalledWith("set_album_rating", { album: "Fake Nudes", rating: 4 });
    expect(onClose).not.toHaveBeenCalled();
    // The row now shows the normalized rating, so the clear button becomes available.
    await waitFor(() => expect(screen.getByLabelText("Clear rating")).not.toBeDisabled());
  });

  it("clears an existing rating", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "set_album_rating" ? -1 : null,
    );
    render(AlbumContextMenu, { ...baseProps, rating: 3 });

    await fireEvent.click(await screen.findByLabelText("Clear rating"));

    expect(invoke).toHaveBeenCalledWith("set_album_rating", { album: "Fake Nudes", rating: -1 });
  });

  it("leaves the rating row out when the host passes no rating", async () => {
    render(AlbumContextMenu, baseProps);
    await screen.findByText("Fake Nudes");
    expect(screen.queryByLabelText("Rate 4 of 5")).not.toBeInTheDocument();
  });
});

describe("AlbumContextMenu.svelte - aligned album actions (#2946)", () => {
  const localFlacSong = {
    id: 1,
    title: "Track 1",
    artist: "Katatonia",
    album: "The Great Cold Distance",
    path: "/music/track1.flac",
    filetype: "FLAC",
    source: "collection",
    musicbrainz_release_group_id: "rg-1234",
  };

  const remoteSong = {
    id: 2,
    title: "Remote Track",
    artist: "Katatonia",
    album: "Remote Album",
    path: "https://server/track.flac",
    filetype: "FLAC",
    source: "web_dav",
    musicbrainz_release_group_id: "",
  };

  it("uses the unified Edit album details… label and navigates when onEditAlbum is omitted", async () => {
    const viewAlbum = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});
    const onClose = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? [localFlacSong] : null,
    );

    render(AlbumContextMenu, {
      x: 0,
      y: 0,
      albumName: "The Great Cold Distance",
      albumKey: "katatonia\u001fthe great cold distance",
      onPlay: () => {},
      onClose,
    });

    await fireEvent.click(await screen.findByText("Edit album details…"));
    expect(viewAlbum).toHaveBeenCalledWith(
      "The Great Cold Distance",
      undefined,
      "katatonia\u001fthe great cold distance",
    );
    expect(onClose).toHaveBeenCalled();
    viewAlbum.mockRestore();
  });

  it("shows Refresh, Retrieve, and CritiqueBrainz when online and runs default handlers", async () => {
    const prevOnline = prefs.onlineEnabled;
    prefs.onlineEnabled = true;
    const rescanSpy = vi.spyOn(collectionStore, "rescanSongs").mockResolvedValue(undefined);
    const toastSpy = vi.spyOn(toastStore, "show");
    const retrieveSpy = vi
      .spyOn(collectionStore, "retrieveAlbumDetails")
      .mockResolvedValue({ added_count: 2 } as never);
    const artSpy = vi
      .spyOn(collectionStore, "retrieveAlbumArt")
      .mockResolvedValue({ disc_uri: null } as never);
    const startTaskSpy = vi.spyOn(tasksStore, "startTask");

    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? [localFlacSong] : null,
    );

    const onClose = vi.fn();
    const { unmount } = render(AlbumContextMenu, {
      x: 0,
      y: 0,
      albumName: "The Great Cold Distance",
      albumKey: "katatonia\u001fthe great cold distance",
      onPlay: () => {},
      onClose,
    });

    const retrieveBtn = await screen.findByText("Retrieve album details");
    await waitFor(() => expect(retrieveBtn.closest("button")).not.toBeDisabled());
    expect(screen.getByText("Review on CritiqueBrainz").closest("button")).not.toBeDisabled();
    expect(await screen.findByText("Verify audio authenticity")).toBeInTheDocument();

    await fireEvent.click(retrieveBtn);
    await waitFor(() =>
      expect(retrieveSpy).toHaveBeenCalledWith(
        "The Great Cold Distance",
        "katatonia\u001fthe great cold distance",
      ),
    );
    expect(startTaskSpy).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
    unmount();

    // Also verify Refresh album default handler
    const { unmount: unmount2 } = render(AlbumContextMenu, {
      x: 0,
      y: 0,
      albumName: "The Great Cold Distance",
      onPlay: () => {},
      onClose: () => {},
    });
    await fireEvent.click(await screen.findByText("Refresh album"));
    await waitFor(() => expect(rescanSpy).toHaveBeenCalledWith([1]));
    expect(toastSpy).toHaveBeenCalled();

    unmount2();
    rescanSpy.mockRestore();
    toastSpy.mockRestore();
    retrieveSpy.mockRestore();
    artSpy.mockRestore();
    startTaskSpy.mockRestore();
    prefs.onlineEnabled = prevOnline;
  });

  it("disables Open in Picard for remote-only albums and hides Verify audio authenticity", async () => {
    const picardSpy = vi.spyOn(picardStore, "available", "get").mockReturnValue(true);
    const prevOnline = prefs.onlineEnabled;
    prefs.onlineEnabled = true;

    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? [remoteSong] : null,
    );

    render(AlbumContextMenu, {
      x: 0,
      y: 0,
      albumName: "Remote Album",
      onPlay: () => {},
      onClose: () => {},
    });

    const picardBtn = (await screen.findByText("Open in Picard")).closest("button");
    await waitFor(() => expect(picardBtn).toBeDisabled());
    expect(picardBtn).toHaveAttribute(
      "title",
      "Open in Picard isn't available for songs on a remote server",
    );
    expect(screen.queryByText("Verify audio authenticity")).not.toBeInTheDocument();
    expect(screen.getByText("Retrieve album details").closest("button")).toBeDisabled();
    expect(screen.getByText("Review on CritiqueBrainz").closest("button")).toBeDisabled();

    picardSpy.mockRestore();
    prefs.onlineEnabled = prevOnline;
  });
});
