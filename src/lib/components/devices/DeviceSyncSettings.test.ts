import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import DeviceSyncSettings from "./DeviceSyncSettings.svelte";
import { devicesStore } from "../../stores/devices.svelte";
import { playlistsStore } from "../../stores/playlists.svelte";
import { i18n } from "../../stores/i18n.svelte";
import type { ConnectedDevice, Playlist } from "../../types";

const GB = 1_000_000_000;

function makeDevice(): ConnectedDevice {
  return {
    id: "E:\\",
    kind: "massStorage",
    model: null,
    defaultName: "HiBy R1",
    storages: [
      {
        id: "E:\\",
        label: null,
        mountPath: "E:\\",
        filesystem: "exFAT",
        totalBytes: 64 * GB,
        freeBytes: 20 * GB,
      },
    ],
    profile: {
      nickname: null,
      icon: null,
      color: null,
      musicPath: "Music",
      playlistsPath: "Playlists",
      reserveBytes: 0,
      supportedFormats: ["flac", "mp3", "aac"],
      maxSampleRate: 48000,
      maxBitDepth: 16,
      convert: { mode: "unsupported", format: "aac", bitrateKbps: 256, maxArtPx: null },
      layout: {
        folderTemplate: "{artist}/{album}/{track} - {title}",
        playlistFormat: "m3u8",
        pathSeparator: "slash",
        folderArt: "none",
      },
    },
    lastSyncedAt: null,
  };
}

function makePlaylist(overrides: Partial<Playlist> & { id: number; name: string }): Playlist {
  return {
    kind: "system_auto",
    is_queue: false,
    is_system: false,
    dynamic_enabled: false,
    dynamic_spec: "",
    population_mode: "all",
    track_count: 10,
    created: 0,
    updated: 0,
    ...overrides,
  };
}

describe("DeviceSyncSettings", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await i18n.setLocale("en-US");
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_transcode_capabilities") {
        return { formats: [] };
      }
      return null;
    });
  });

  it("displays and sorts playlists with their full fill-mode title", async () => {
    playlistsStore.playlists = [
      makePlaylist({
        id: 1,
        name: "Country",
        dynamic_enabled: true,
        dynamic_spec: "genre:Country",
        population_mode: "deep_cuts",
      }),
      makePlaylist({
        id: 2,
        name: "Rock",
        dynamic_enabled: true,
        dynamic_spec: "genre:Rock",
        population_mode: "favourites",
      }),
      makePlaylist({
        id: 3,
        name: "Ambient",
        dynamic_enabled: true,
        dynamic_spec: "genre:Ambient",
        population_mode: "discover",
      }),
    ];

    vi.spyOn(devicesStore, "refreshSyncState").mockResolvedValue({
      settings: {
        storageId: null,
        sources: [{ kind: "playlist", id: 1 }],
        unselected: "remove",
      },
      lastSummary: null,
      running: false,
    });
    vi.spyOn(devicesStore, "planSync").mockResolvedValue(null as never);

    const { getByText, getByRole, queryByText } = render(DeviceSyncSettings, {
      props: { device: makeDevice() },
    });

    await waitFor(() => {
      expect(getByText("Country Deep Cuts")).toBeInTheDocument();
    });
    expect(queryByText("Country")).not.toBeInTheDocument();

    await fireEvent.click(getByRole("button", { name: /add playlists/i }));

    const listbox = getByRole("listbox");
    expect(listbox).toHaveTextContent("Ambient Discover");
    expect(listbox).toHaveTextContent("Rock Favorites");

    const buttons = Array.from(listbox.querySelectorAll("button")).map((b) =>
      b.textContent?.trim(),
    );
    expect(buttons.indexOf("Ambient Discover")).toBeLessThan(buttons.indexOf("Rock Favorites"));
  });
});
