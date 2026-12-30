import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { save } from "@tauri-apps/plugin-dialog";
import ExportPlaylistModal from "./ExportPlaylistModal.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { toastStore } from "../stores/toast.svelte";
import type { Playlist } from "../types";

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: vi.fn(),
}));

describe("ExportPlaylistModal.svelte", () => {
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

  it("renders inside an accessible modal dialog labelled by its title", () => {
    const { getByRole } = render(ExportPlaylistModal, {
      props: { playlist: mockPlaylist, onClose: vi.fn() },
    });

    const dialog = getByRole("dialog", { name: /Export playlist/i });
    expect(dialog).toBeInTheDocument();
    expect(dialog).toHaveAttribute("aria-modal", "true");
  });

  it("calls onClose on Escape key", async () => {
    const onClose = vi.fn();
    render(ExportPlaylistModal, {
      props: { playlist: mockPlaylist, onClose },
    });

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("calls onClose when clicking the backdrop, not the dialog body", async () => {
    const onClose = vi.fn();
    const { getByRole } = render(ExportPlaylistModal, {
      props: { playlist: mockPlaylist, onClose },
    });

    const dialog = getByRole("dialog");
    await fireEvent.click(dialog);
    expect(onClose).not.toHaveBeenCalled();

    const backdrop = dialog.parentElement as HTMLElement;
    await fireEvent.click(backdrop);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("calls onClose when clicking Cancel or the header close button", async () => {
    const onClose = vi.fn();
    const { getByRole } = render(ExportPlaylistModal, {
      props: { playlist: mockPlaylist, onClose },
    });

    await fireEvent.click(getByRole("button", { name: /^Cancel$/i }));
    await fireEvent.click(getByRole("button", { name: /^Close$/i }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("exports with the selected path mode and closes on success", async () => {
    vi.mocked(save).mockResolvedValue("/tmp/Summer Vibes.m3u8");
    const exportSpy = vi.spyOn(playlistsStore, "exportPlaylist").mockResolvedValue(undefined);
    try {
      const onClose = vi.fn();
      const { getByRole, getByLabelText } = render(ExportPlaylistModal, {
        props: { playlist: mockPlaylist, onClose },
      });

      await fireEvent.click(getByLabelText(/absolute/i));
      await fireEvent.click(getByRole("button", { name: /^Export$/i }));

      expect(save).toHaveBeenCalledWith(
        expect.objectContaining({ defaultPath: "Summer Vibes.m3u8" }),
      );
      expect(exportSpy).toHaveBeenCalledWith(12, "/tmp/Summer Vibes.m3u8", false);
      expect(onClose).toHaveBeenCalledTimes(1);
    } finally {
      exportSpy.mockRestore();
    }
  });

  it("shows an error toast and stays open when export fails", async () => {
    vi.mocked(save).mockResolvedValue("/tmp/Summer Vibes.m3u8");
    const exportSpy = vi
      .spyOn(playlistsStore, "exportPlaylist")
      .mockRejectedValue(new Error("disk full"));
    const toastErrorSpy = vi.spyOn(toastStore, "error");
    const consoleErrorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      const onClose = vi.fn();
      const { getByRole } = render(ExportPlaylistModal, {
        props: { playlist: mockPlaylist, onClose },
      });

      await fireEvent.click(getByRole("button", { name: /^Export$/i }));

      await vi.waitFor(() => {
        expect(toastErrorSpy).toHaveBeenCalledWith(
          "Couldn't export the playlist.",
          "disk full",
          undefined,
        );
      });
      expect(onClose).not.toHaveBeenCalled();
    } finally {
      exportSpy.mockRestore();
      toastErrorSpy.mockRestore();
      consoleErrorSpy.mockRestore();
    }
  });
});
