import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import ArtistContextMenu from "./ArtistContextMenu.svelte";
import { invoke } from "@tauri-apps/api/core";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { pinnedStore } from "../stores/pinned.svelte";
import { prefs } from "../stores/prefs.svelte";
import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
import { picardStore } from "../stores/picard.svelte";
import { toastStore } from "../stores/toast.svelte";

describe("ArtistContextMenu.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders artist name header and actions", () => {
    const { getByText } = render(ArtistContextMenu, {
      props: {
        x: 100,
        y: 100,
        artistName: "Radiohead",
        onClose: vi.fn(),
      },
    });

    expect(getByText("Radiohead")).toBeInTheDocument();
    expect(getByText("Play artist")).toBeInTheDocument();
    expect(getByText("Add to queue")).toBeInTheDocument();
    expect(getByText("Pin to home")).toBeInTheDocument();
  });

  it("calls onPlay and onClose when Play Artist is clicked", async () => {
    const onPlay = vi.fn();
    const onClose = vi.fn();
    const { getByText } = render(ArtistContextMenu, {
      props: {
        x: 100,
        y: 100,
        artistName: "Radiohead",
        onPlay,
        onClose,
      },
    });

    await fireEvent.click(getByText("Play artist"));
    expect(onPlay).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("calls onAddToQueue and onClose when Add to Queue is clicked", async () => {
    const onAddToQueue = vi.fn();
    const onClose = vi.fn();
    const { getByText } = render(ArtistContextMenu, {
      props: {
        x: 100,
        y: 100,
        artistName: "Radiohead",
        onAddToQueue,
        onClose,
      },
    });

    await fireEvent.click(getByText("Add to queue"));
    expect(onAddToQueue).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("shows Unpin from Home when already pinned and calls pinnedStore.toggle", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const toggleSpy = vi.spyOn(pinnedStore, "toggle").mockResolvedValue();
    const onClose = vi.fn();

    const { getByText } = render(ArtistContextMenu, {
      props: {
        x: 100,
        y: 100,
        artistName: "Radiohead",
        onClose,
      },
    });

    const unpinBtn = getByText("Unpin from home");
    expect(unpinBtn).toBeInTheDocument();

    await fireEvent.click(unpinBtn);
    expect(toggleSpy).toHaveBeenCalledWith("artist", "Radiohead");
    expect(onClose).toHaveBeenCalled();
  });

  it("offers the same library actions as the album menu", () => {
    const prevOnline = prefs.onlineEnabled;
    prefs.onlineEnabled = true;
    try {
      const { getByText } = render(ArtistContextMenu, {
        props: { x: 100, y: 100, artistName: "Radiohead", onClose: vi.fn() },
      });

      expect(getByText("Edit artist details…")).toBeInTheDocument();
      expect(getByText("Refresh artist")).toBeInTheDocument();
      expect(getByText("Retrieve artist details")).toBeInTheDocument();
      expect(getByText("Retrieve artist image")).toBeInTheDocument();
      expect(getByText("Open in Picard")).toBeInTheDocument();
      expect(getByText("Share card…")).toBeInTheDocument();
      expect(getByText("Don't include in stats")).toBeInTheDocument();
    } finally {
      prefs.onlineEnabled = prevOnline;
    }
  });

  it("navigates to the artist view when Edit artist details… is clicked", async () => {
    const viewArtist = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});
    const onClose = vi.fn();
    const { getByText } = render(ArtistContextMenu, {
      props: { x: 100, y: 100, artistName: "Radiohead", onClose },
    });

    await fireEvent.click(getByText("Edit artist details…"));
    expect(viewArtist).toHaveBeenCalledWith("Radiohead");
    expect(onClose).toHaveBeenCalled();
    viewArtist.mockRestore();
  });

  it("hides online retrieve actions when offline", () => {
    const prevOnline = prefs.onlineEnabled;
    prefs.onlineEnabled = false;
    try {
      const { queryByText } = render(ArtistContextMenu, {
        props: { x: 100, y: 100, artistName: "Radiohead", onClose: vi.fn() },
      });

      expect(queryByText("Retrieve artist details")).not.toBeInTheDocument();
      expect(queryByText("Retrieve artist image")).not.toBeInTheDocument();
    } finally {
      prefs.onlineEnabled = prevOnline;
    }
  });

  it("runs Refresh artist and Retrieve actions when online with an MBID", async () => {
    const prevOnline = prefs.onlineEnabled;
    prefs.onlineEnabled = true;
    const rescanSpy = vi.spyOn(collectionStore, "rescanSongs").mockResolvedValue(undefined);
    const artworkSpy = vi
      .spyOn(collectionStore, "getExtendedArtworkForArtist")
      .mockResolvedValue({} as never);
    const retrieveDetailsSpy = vi
      .spyOn(collectionStore, "retrieveArtistDetails")
      .mockResolvedValue({ added_count: 2 } as never);
    const retrieveImageSpy = vi
      .spyOn(collectionStore, "retrieveArtistImage")
      .mockResolvedValue({ uri: "file:///img.jpg", source: "fanart" } as never);
    const toastSpy = vi.spyOn(toastStore, "show");

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_artist") {
        return [{ id: 1, artist: "Radiohead", musicbrainz_artist_id: "mbid-123" }];
      }
      return undefined;
    });

    try {
      const { getByText } = render(ArtistContextMenu, {
        props: { x: 100, y: 100, artistName: "Radiohead", onClose: vi.fn() },
      });

      const detailsBtn = await vi.waitFor(() => {
        const btn = getByText("Retrieve artist details").closest("button");
        expect(btn).not.toBeDisabled();
        return btn!;
      });
      await fireEvent.click(detailsBtn);
      await vi.waitFor(() => expect(retrieveDetailsSpy).toHaveBeenCalledWith("Radiohead"));

      await fireEvent.click(getByText("Retrieve artist image"));
      await vi.waitFor(() => expect(retrieveImageSpy).toHaveBeenCalledWith("Radiohead"));

      await fireEvent.click(getByText("Refresh artist"));
      await vi.waitFor(() => expect(rescanSpy).toHaveBeenCalledWith([1]));
      await vi.waitFor(() => expect(artworkSpy).toHaveBeenCalledWith("Radiohead", true));
      await vi.waitFor(() => expect(toastSpy).toHaveBeenCalled());
    } finally {
      prefs.onlineEnabled = prevOnline;
      rescanSpy.mockRestore();
      artworkSpy.mockRestore();
      retrieveDetailsSpy.mockRestore();
      retrieveImageSpy.mockRestore();
      toastSpy.mockRestore();
    }
  });

  it("disables Open in Picard when all tracks for the artist are remote", async () => {
    picardStore.path = "C:/Picard/picard.exe";
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_artist") {
        return [{ id: 1, artist: "Radiohead", source: "web_dav", path: "https://server/a.flac" }];
      }
      return undefined;
    });

    const { getByText } = render(ArtistContextMenu, {
      props: { x: 100, y: 100, artistName: "Radiohead", onClose: vi.fn() },
    });

    await vi.waitFor(() => {
      const btn = getByText("Open in Picard").closest("button");
      expect(btn).toBeDisabled();
    });
  });

  it("Open in Picard sends every song by the artist", async () => {
    picardStore.path = "C:/Picard/picard.exe";
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_artist") return [{ id: 7 }, { id: 9 }];
      return undefined;
    });
    const onClose = vi.fn();
    const { getByText } = render(ArtistContextMenu, {
      props: { x: 100, y: 100, artistName: "Radiohead", onClose },
    });

    await fireEvent.click(getByText("Open in Picard"));
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(invoke).toHaveBeenCalledWith("get_songs_by_artist", { artist: "Radiohead" });
    expect(invoke).toHaveBeenCalledWith("open_in_picard", { songIds: [7, 9] });
  });

  it("toggles the artist's stats exclusion", async () => {
    let excluded: [string, string][] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      const a = args as { entityType: string; entityKey: string; excluded: boolean } | undefined;
      if (cmd === "set_stats_excluded" && a) {
        excluded = a.excluded ? [[a.entityType, a.entityKey]] : [];
      }
      if (cmd === "get_stats_exclusions") return excluded;
      return undefined;
    });
    await statsExclusionsStore.refresh();

    const { getByText } = render(ArtistContextMenu, {
      props: { x: 100, y: 100, artistName: "Radiohead", onClose: vi.fn() },
    });

    await fireEvent.click(getByText("Don't include in stats"));
    await vi.waitFor(() =>
      expect(statsExclusionsStore.isExcluded("artist", "Radiohead")).toBe(true),
    );
  });

  it("Share Card hides the menu without closing, so the share dialog can open", async () => {
    vi.mocked(invoke).mockResolvedValue([]);
    const onClose = vi.fn();
    const { getByText, queryByText } = render(ArtistContextMenu, {
      props: { x: 100, y: 100, artistName: "Radiohead", onClose },
    });

    await fireEvent.click(getByText("Share card…"));
    expect(queryByText("Play artist")).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("triggers Start Artist Radio and calls start_radio IPC command", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({
      songIds: [1, 2, 3],
      contextName: "Radiohead Radio",
      seedTitle: "Radiohead",
      songCount: 3,
    });
    const onClose = vi.fn();
    const { getByText } = render(ArtistContextMenu, {
      props: { x: 100, y: 100, artistName: "Radiohead", onClose },
    });

    await fireEvent.click(getByText("Start artist radio"));
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(invoke).toHaveBeenCalledWith("start_radio", {
      seed: { type: "artist", artist: "Radiohead" },
      limit: null,
    });
  });
});
