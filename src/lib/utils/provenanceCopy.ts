import { formatNumber, i18n } from "../stores/i18n.svelte";
import type { ProvenanceVerdict, SongProvenance } from "../types";

export interface ProvenanceCopy {
  /** Verdict, with the spectral cutoff when it tells the story, e.g. "Authentic Lossless (~21.0 kHz)". */
  label: string;
  /** One plain-language sentence on what the analysis found; empty when the result lacks the numbers. */
  detail: string;
  /** True for verdicts that suggest the file is not what its container claims. */
  suspect: boolean;
}

const LABELS: Record<ProvenanceVerdict, [key: string, fallback: string]> = {
  authentic: ["playerBar.provenanceAuthentic", "Authentic Lossless"],
  authentic_hires: ["playerBar.provenanceAuthenticHiRes", "Authentic Hi-Res"],
  suspected_lossy: ["playerBar.provenanceSuspectedLossy", "Suspected Lossy"],
  suspected_upsampled: ["playerBar.provenanceSuspectedUpsampled", "Suspected Upsample"],
  padded_bit_depth: ["playerBar.provenancePaddedBitDepth", "Padded Bit Depth"],
};

/** Whether a verdict (as stored, so possibly an unknown string) flags the file as suspect. */
export function isSuspectVerdict(verdict: string | undefined): boolean {
  return (
    verdict === "suspected_lossy" ||
    verdict === "suspected_upsampled" ||
    verdict === "padded_bit_depth"
  );
}

/** Localized short label for a stored verdict, falling back to "Authentic Lossless" like the backend's default. */
export function provenanceVerdictLabel(verdict: string): string {
  const [key, fallback] = LABELS[verdict as ProvenanceVerdict] ?? LABELS.authentic;
  return i18n.t(key, {}, fallback);
}

function khz(hz: number): string {
  return formatNumber(hz / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
}

/**
 * Localized copy for one provenance result. Built from the structured fields,
 * not the backend's `description`, which is English-only.
 */
export function describeProvenance(p: SongProvenance): ProvenanceCopy {
  const base = provenanceVerdictLabel(p.verdict);
  const showCutoff =
    p.cutoff_hz != null && (p.verdict === "authentic" || p.verdict === "suspected_lossy");
  const label = showCutoff ? `${base} (~${khz(p.cutoff_hz!)} kHz)` : base;

  const bits = p.effective_bit_depth;
  const rate = p.effective_sample_rate;
  let detail = "";
  switch (p.verdict) {
    case "authentic":
      if (bits != null)
        detail = i18n.t(
          "playerBar.provenanceDetailAuthentic",
          { bits },
          "Full frequency range with {bits}-bit precision.",
        );
      break;
    case "authentic_hires":
      if (bits != null && rate != null)
        detail = i18n.t(
          "playerBar.provenanceDetailAuthenticHiRes",
          { rate: khz(rate), bits },
          "Real {rate} kHz, {bits}-bit content.",
        );
      break;
    case "suspected_lossy":
      detail = i18n.t(
        "playerBar.provenanceDetailSuspectedLossy",
        {},
        "High frequencies are cut off, a sign it was made from a lossy file such as an MP3.",
      );
      break;
    case "suspected_upsampled":
      if (rate != null)
        detail = i18n.t(
          "playerBar.provenanceDetailSuspectedUpsampled",
          { rate: khz(rate) },
          "Likely upsampled from {rate} kHz; the extra resolution holds no new detail.",
        );
      break;
    case "padded_bit_depth":
      if (bits != null)
        detail = i18n.t(
          "playerBar.provenanceDetailPaddedBitDepth",
          { bits },
          "Only {bits} bits carry audio; the rest is padding.",
        );
      break;
  }

  return { label, detail, suspect: isSuspectVerdict(p.verdict) };
}
