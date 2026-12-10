import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import ProvenanceRow from "./ProvenanceRow.svelte";
import { provenanceStore } from "../stores/provenance.svelte";
import type { Song, SongProvenance } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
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

function analyzed(overrides: Partial<SongProvenance> = {}): SongProvenance {
  return {
    song_id: 5,
    verdict: "authentic",
    cutoff_hz: 21_000,
    effective_bit_depth: 16,
    description: "",
    is_stale: false,
    analyzed_at: 0,
    ...overrides,
  };
}

describe("ProvenanceRow", () => {
  beforeEach(() => {
    provenanceStore.details = new Map();
  });

  it("shows the verdict, cutoff and a plain-language detail for an analyzed file", () => {
    provenanceStore.details = new Map([[5, analyzed()]]);
    const { getByTestId } = render(ProvenanceRow, { song });

    // Raw textContent: toHaveTextContent would collapse the label's no-break space.
    expect(getByTestId("provenance-verdict").textContent).toContain(
      "Authentic lossless (\u2068~21.0\u00a0kHz\u2069)",
    );
    expect(getByTestId("provenance-detail")).toHaveTextContent(
      "Full frequency range with 16-bit precision.",
    );
    expect(getByTestId("provenance-detail")).toHaveClass("text-start");
    expect(getByTestId("provenance-detail")).not.toHaveClass("text-end");
  });

  it("marks a stale result", () => {
    provenanceStore.details = new Map([[5, analyzed({ is_stale: true })]]);
    const { getByText } = render(ProvenanceRow, { song });
    expect(getByText("(stale)")).toBeInTheDocument();
  });

  it("offers Verify for an unanalyzed file and runs it for that song", async () => {
    const verify = vi.spyOn(provenanceStore, "verifySongs").mockResolvedValue(1);
    const { getByText, getByRole } = render(ProvenanceRow, { song });

    expect(getByText("Unverified")).toBeInTheDocument();
    await fireEvent.click(getByRole("button", { name: "Verify" }));
    expect(verify).toHaveBeenCalledWith([5], "Test Track");
  });

  it("renders nothing for lossy or streamed songs", () => {
    const mp3 = render(ProvenanceRow, { song: { ...song, filetype: "MP3" } });
    expect(mp3.queryByTestId("provenance-row")).toBeNull();
    const stream = render(ProvenanceRow, { song: { ...song, source: "stream" } as Song });
    expect(stream.queryByTestId("provenance-row")).toBeNull();
  });
});
