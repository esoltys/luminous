import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import IntegrityRow from "./IntegrityRow.svelte";
import type { Song } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

const song: Song = {
  id: 5,
  source: "local_file",
  filetype: "FLAC",
  path: "/music/test.flac",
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

describe("IntegrityRow", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset().mockResolvedValue(null);
  });

  it("renders nothing when the track has no integrity issue", async () => {
    const { queryByTestId } = render(IntegrityRow, { song });
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_song_integrity", { songId: 5 });
    });
    expect(queryByTestId("integrity-row")).toBeNull();
  });

  it("renders nothing and skips backend lookup for non-local tracks", () => {
    const { queryByTestId } = render(IntegrityRow, {
      song: { ...song, source: "stream" } as Song,
    });
    expect(invoke).not.toHaveBeenCalled();
    expect(queryByTestId("integrity-row")).toBeNull();
  });

  it("renders warning label and plain-language detail when a warning exists", async () => {
    vi.mocked(invoke).mockResolvedValue({
      status: "warning",
      error_detail: "FLAC MD5 checksum mismatch",
      verified_at: 123,
    });
    const { findByTestId } = render(IntegrityRow, { song });
    expect((await findByTestId("integrity-status")).textContent).toContain("Checksum mismatch");
    expect(await findByTestId("integrity-detail")).toHaveTextContent(/fingerprint doesn't match/i);
  });

  it("renders corrupt label and detail when a corrupt record exists", async () => {
    vi.mocked(invoke).mockResolvedValue({
      status: "corrupt",
      error_detail: "Corrupt FLAC audio frame: bad crc",
      verified_at: 123,
    });
    const { findByTestId } = render(IntegrityRow, { song });
    expect((await findByTestId("integrity-status")).textContent).toContain("Damaged audio");
    expect(await findByTestId("integrity-detail")).toBeInTheDocument();
  });
});
