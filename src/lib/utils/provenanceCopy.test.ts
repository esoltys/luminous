import { describe, it, expect } from "vitest";
import { describeProvenance, isSuspectVerdict, provenanceVerdictLabel } from "./provenanceCopy";
import type { ProvenanceVerdict, SongProvenance } from "../types";

function result(overrides: Partial<SongProvenance>): SongProvenance {
  return {
    song_id: 1,
    verdict: "authentic",
    description: "English backend text",
    is_stale: false,
    analyzed_at: 0,
    ...overrides,
  };
}

describe("describeProvenance", () => {
  it("adds the cutoff to authentic and suspected-lossy labels", () => {
    expect(describeProvenance(result({ cutoff_hz: 21_000, effective_bit_depth: 16 })).label).toBe(
      "Authentic Lossless (\u2068~21.0\u00a0kHz\u2069)",
    );
    const lossy = describeProvenance(result({ verdict: "suspected_lossy", cutoff_hz: 16_000 }));
    expect(lossy.label).toBe("Suspected Lossy (\u2068~16.0\u00a0kHz\u2069)");
    expect(lossy.suspect).toBe(true);
    expect(lossy.detail).toContain("lossy file");
  });

  it("builds the detail from structured fields, never the backend description", () => {
    const hires = describeProvenance(
      result({
        verdict: "authentic_hires",
        effective_sample_rate: 96_000,
        effective_bit_depth: 24,
      }),
    );
    expect(hires.label).toBe("Authentic Hi-Res");
    expect(hires.detail).toBe("Real 96.0 kHz, 24-bit content.");
    expect(hires.detail).not.toContain("English backend text");

    expect(
      describeProvenance(result({ verdict: "padded_bit_depth", effective_bit_depth: 16 })).detail,
    ).toBe("Only 16 bits carry audio; the rest is padding.");
    expect(
      describeProvenance(
        result({
          verdict: "suspected_upsampled",
          cutoff_hz: 22_000,
          effective_sample_rate: 44_100,
        }),
      ),
    ).toMatchObject({ label: "Suspected Upsample", suspect: true });
  });

  it("leaves the detail empty when the numbers it needs are missing", () => {
    expect(describeProvenance(result({})).detail).toBe("");
    expect(describeProvenance(result({ verdict: "authentic_hires" })).detail).toBe("");
  });
});

describe("verdict helpers", () => {
  it("flags only the suspect verdicts and labels unknown ones as authentic", () => {
    expect(isSuspectVerdict("suspected_lossy")).toBe(true);
    expect(isSuspectVerdict("padded_bit_depth")).toBe(true);
    expect(isSuspectVerdict("authentic_hires")).toBe(false);
    // A verdict the backend adds before the frontend knows it.
    expect(provenanceVerdictLabel("something_new" as ProvenanceVerdict)).toBe("Authentic Lossless");
  });
});
