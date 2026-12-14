import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import DeviceSyncTab from "./DeviceSyncTab.svelte";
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

describe("DeviceSyncTab", () => {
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

    const { getByText, getByRole, queryByText } = render(DeviceSyncTab, {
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

  describe("Sync settings card", () => {
    beforeEach(() => {
      playlistsStore.playlists = [];
      vi.spyOn(devicesStore, "refreshSyncState").mockResolvedValue({
        settings: { storageId: null, sources: [], unselected: "remove" },
        lastSummary: null,
        running: false,
      });
      vi.spyOn(devicesStore, "planSync").mockResolvedValue(null as never);
    });

    it("keeps the profile settings off the page until the card is opened", async () => {
      const { findByRole, queryByLabelText, getByRole, getByLabelText } = render(DeviceSyncTab, {
        props: { device: makeDevice() },
      });

      const card = await findByRole("button", { name: "Sync settings…" });
      // The selection's own settings stay on the page.
      expect(getByRole("radiogroup", { name: "Songs you unselect" })).toBeInTheDocument();
      expect(queryByLabelText("Convert")).not.toBeInTheDocument();
      expect(queryByLabelText("Folders on the device")).not.toBeInTheDocument();

      await fireEvent.click(card);

      expect(getByRole("dialog", { name: "Sync settings" })).toBeInTheDocument();
      expect(getByLabelText("Convert")).toBeInTheDocument();
      expect(getByLabelText("Playlist files")).toBeInTheDocument();
      expect(getByLabelText("Space to keep free")).toBeInTheDocument();
    });

    it("summarises the profile on the card", async () => {
      const { findByText } = render(DeviceSyncTab, { props: { device: makeDevice() } });
      expect(await findByText("AAC 256 when needed · M3U8")).toBeInTheDocument();
    });

    it("saves an edit made just before the modal closes", async () => {
      vi.useFakeTimers();
      try {
        const { findByRole, getByLabelText, getByRole, queryByRole } = render(DeviceSyncTab, {
          props: { device: makeDevice() },
        });
        await fireEvent.click(await findByRole("button", { name: "Sync settings…" }));

        await fireEvent.change(getByLabelText("Convert"), { target: { value: "never" } });
        await fireEvent.click(getByRole("button", { name: "Close" }));
        expect(queryByRole("dialog")).not.toBeInTheDocument();

        await vi.advanceTimersByTimeAsync(400);
        expect(invoke).toHaveBeenCalledWith("update_device_profile", {
          id: "E:\\",
          profile: expect.objectContaining({
            convert: expect.objectContaining({ mode: "never" }),
          }),
        });
      } finally {
        vi.useRealTimers();
      }
    });
  });

  describe("Folders on the device card", () => {
    beforeEach(() => {
      playlistsStore.playlists = [];
      vi.spyOn(devicesStore, "refreshSyncState").mockResolvedValue({
        settings: { storageId: null, sources: [], unselected: "remove" },
        lastSummary: null,
        running: false,
      });
      vi.spyOn(devicesStore, "planSync").mockResolvedValue(null as never);
    });

    it("opens the Folders on the device modal with Default, Alternative, and Custom options", async () => {
      const { findByRole, getByRole, getByLabelText, queryByLabelText } = render(DeviceSyncTab, {
        props: { device: makeDevice() },
      });

      const card = await findByRole("button", { name: "Folders on the device settings…" });
      expect(queryByLabelText("Filename template pattern")).not.toBeInTheDocument();

      await fireEvent.click(card);

      expect(getByRole("dialog", { name: "Folders on the device" })).toBeInTheDocument();
      expect(getByRole("button", { name: /Default/ })).toBeInTheDocument();
      expect(getByRole("button", { name: /Alternative/ })).toBeInTheDocument();
      expect(getByRole("button", { name: "Custom" })).toBeInTheDocument();
      // makeDevice() has a custom folderTemplate, so Custom's input is shown immediately.
      expect(getByLabelText("Filename template pattern")).toBeInTheDocument();
    });

    it("saves a preset choice when switching from Custom to Alternative", async () => {
      vi.useFakeTimers();
      try {
        const { findByRole, getByRole } = render(DeviceSyncTab, {
          props: { device: makeDevice() },
        });
        await fireEvent.click(
          await findByRole("button", { name: "Folders on the device settings…" }),
        );

        await fireEvent.click(getByRole("button", { name: /Alternative/ }));
        await vi.advanceTimersByTimeAsync(400);

        expect(invoke).toHaveBeenCalledWith("update_device_profile", {
          id: "E:\\",
          profile: expect.objectContaining({
            layout: expect.objectContaining({
              folderTemplate: "%albumartist/{%album/}{%disc-}{%track }%title",
            }),
          }),
        });
      } finally {
        vi.useRealTimers();
      }
    });
  });
});
