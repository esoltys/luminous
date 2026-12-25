import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import PlaylistCardContextMenu from "./PlaylistCardContextMenu.svelte";
import { invoke } from "@tauri-apps/api/core";
import { pinnedStore } from "../stores/pinned.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { devicesStore } from "../stores/devices.svelte";
import type { ConnectedDevice, Playlist } from "../types";

describe("PlaylistCardContextMenu.svelte", () => {
  const mockPlaylist: Playlist = {
    id: 12,
    name: "Summer Vibes",
    dynamic_enabled: false,
    is_queue: false,
    kind: "custom",
    created: 0,
    updated: 0,
    track_count: 8,
  };

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders playlist title and actions", () => {
    const { getByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: mockPlaylist,
        onClose: vi.fn(),
      },
    });

    expect(getByText("Summer Vibes")).toBeInTheDocument();
    expect(getByText("Play playlist")).toBeInTheDocument();
    expect(getByText("Add to queue")).toBeInTheDocument();
    expect(getByText("Pin to home")).toBeInTheDocument();
  });

  it("calls onPlay and onClose when Play Playlist is clicked", async () => {
    const onPlay = vi.fn();
    const onClose = vi.fn();
    const { getByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: mockPlaylist,
        onPlay,
        onClose,
      },
    });

    await fireEvent.click(getByText("Play playlist"));
    expect(onPlay).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("calls onAddToQueue and onClose when Add to Queue is clicked", async () => {
    const onAddToQueue = vi.fn();
    const onClose = vi.fn();
    const { getByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: mockPlaylist,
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

    const { getByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: mockPlaylist,
        onClose,
      },
    });

    const unpinBtn = getByText("Unpin from home");
    expect(unpinBtn).toBeInTheDocument();

    await fireEvent.click(unpinBtn);
    expect(toggleSpy).toHaveBeenCalledWith("playlist", "12");
    expect(onClose).toHaveBeenCalled();
  });

  it("omits Add to queue, Pin, and CoverArtMenuItems when playlist is the queue", () => {
    const queuePlaylist: Playlist = { ...mockPlaylist, kind: "queue", is_queue: true };
    const { queryByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: queuePlaylist,
        onClose: vi.fn(),
      },
    });

    expect(queryByText("Add to queue")).toBeNull();
    expect(queryByText("Pin to home")).toBeNull();
    expect(queryByText("Unpin from home")).toBeNull();
    expect(queryByText(/cover art/i)).toBeNull();
  });

  it("offers no Pin to Home for a station list (#2470)", () => {
    const { queryByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: { ...mockPlaylist, kind: "station_list" } as Playlist,
        onClose: vi.fn(),
      },
    });

    expect(queryByText("Pin to home")).toBeNull();
  });

  it("offers no Add to device for a station list (#2479)", () => {
    devicesStore.devices = [{ id: "dev1", defaultName: "Walkman", profile: {} } as ConnectedDevice];
    vi.spyOn(devicesStore, "refreshSyncState").mockResolvedValue(null);
    const props = { x: 100, y: 100, onClose: vi.fn() };
    const custom = render(PlaylistCardContextMenu, { props: { ...props, playlist: mockPlaylist } });
    expect(custom.queryByText(/Walkman/)).not.toBeNull();
    custom.unmount();

    const stations = render(PlaylistCardContextMenu, {
      props: { ...props, playlist: { ...mockPlaylist, kind: "station_list" } as Playlist },
    });
    expect(stations.queryByText(/Walkman/)).toBeNull();
    devicesStore.devices = [];
    vi.restoreAllMocks();
  });

  it("shows Refresh and Edit smart playlist for smart playlists", () => {
    const smartPlaylist: Playlist = {
      ...mockPlaylist,
      kind: "smart",
      dynamic_enabled: true,
      dynamic_spec: "genre:Rock",
    };
    const { getByText } = render(PlaylistCardContextMenu, {
      props: { x: 100, y: 100, playlist: smartPlaylist, onClose: vi.fn() },
    });

    expect(getByText("Refresh playlist")).toBeInTheDocument();
    expect(getByText("Edit smart playlist…")).toBeInTheDocument();
  });

  it("shows Make active for inactive custom playlists and hides it when active", () => {
    playlistsStore.pinnedPlaylistId = 999;
    const inactive = render(PlaylistCardContextMenu, {
      props: { x: 100, y: 100, playlist: mockPlaylist, onClose: vi.fn() },
    });
    expect(inactive.getByText("Make active")).toBeInTheDocument();
    inactive.unmount();

    playlistsStore.pinnedPlaylistId = mockPlaylist.id;
    const active = render(PlaylistCardContextMenu, {
      props: { x: 100, y: 100, playlist: mockPlaylist, onClose: vi.fn() },
    });
    expect(active.queryByText("Make active")).toBeNull();
    playlistsStore.pinnedPlaylistId = null;
  });

  it("hides the menu and opens ConfirmDialog when Delete playlist is clicked", async () => {
    const { getByText, queryByText } = render(PlaylistCardContextMenu, {
      props: { x: 100, y: 100, playlist: mockPlaylist, onClose: vi.fn() },
    });

    await fireEvent.click(getByText("Delete…"));
    expect(queryByText("Play playlist")).toBeNull();
    expect(getByText(/Are you sure you want to delete the playlist/i)).toBeInTheDocument();
  });

  it("hides the menu and opens ExportPlaylistModal when Export playlist is clicked", async () => {
    const { getByText, queryByText } = render(PlaylistCardContextMenu, {
      props: { x: 100, y: 100, playlist: mockPlaylist, onClose: vi.fn() },
    });

    await fireEvent.click(getByText(/Export playlist/i));
    expect(queryByText("Play playlist")).toBeNull();
    expect(getByText("Use relative (portable) file paths")).toBeInTheDocument();
  });

  it("names a portal file by its host path in the delete dialog", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "resolve_display_path" ? "/home/me/Music" : [],
    );
    const { getByRole, findByText } = render(PlaylistCardContextMenu, {
      props: {
        x: 100,
        y: 100,
        playlist: { ...mockPlaylist, source_path: "/run/user/1000/doc/abc/Music/mix.m3u" },
        onClose: vi.fn(),
      },
    });

    await fireEvent.click(getByRole("menuitem", { name: /delete/i }));

    expect(await findByText(/\/home\/me\/Music\/mix\.m3u/)).toBeInTheDocument();
  });
});
