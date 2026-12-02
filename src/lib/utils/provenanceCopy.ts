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

/** Whether a verdict suggests the file is not what its container claims. */
export function isSuspectVerdict(verdict: ProvenanceVerdict): boolean {
  return (
    verdict === "suspected_lossy" ||
    verdict === "suspected_upsampled" ||
    verdict === "padded_bit_depth"
  );
}

/** Localized short label for a verdict. */
export function provenanceVerdictLabel(verdict: ProvenanceVerdict): string {
  // The type is the contract, but the value crosses IPC unchecked; a verdict
  // added backend-side first reads as the backend's default, not as `undefined`.
  const [key, fallback] = LABELS[verdict] ?? LABELS.authentic;
  return i18n.t(key, {}, fallback);
}

function khz(hz: number): string {
  return formatNumber(hz / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
}

export interface ProvenanceGroupCopy {
  label: string;
  description: string;
}

/**
 * Localized group-level label and plain-language explanation for a provenance
 * `issue_code` (`suspected_lossy`, `suspected_upsampled`, `padded_bit_depth`).
 */
export function describeProvenanceCode(issueCode: string): ProvenanceGroupCopy {
  switch (issueCode) {
    case "suspected_lossy":
      return {
        label: i18n.t("playerBar.provenanceSuspectedLossy", {}, "Suspected Lossy"),
        description: i18n.t(
          "playerBar.provenanceDetailSuspectedLossy",
          {},
          "High frequencies are cut off, a sign it was made from a lossy file such as an MP3.",
        ),
      };
    case "suspected_upsampled":
      return {
        label: i18n.t("playerBar.provenanceSuspectedUpsampled", {}, "Suspected Upsample"),
        description: i18n.t(
          "curation.provenanceGroupUpsampledDesc",
          {},
          "Audio spectrum stops at a lower sample rate than the file container claims; the extra resolution holds no new detail.",
        ),
      };
    case "padded_bit_depth":
      return {
        label: i18n.t("playerBar.provenancePaddedBitDepth", {}, "Padded Bit Depth"),
        description: i18n.t(
          "curation.provenanceGroupPaddedDesc",
          {},
          "Only a subset of the container's bits carry audio; the remaining bits are zero-padding.",
        ),
      };
    default:
      return { label: issueCode, description: "" };
  }
}

/**
 * Localized copy for one provenance result. Built from the structured fields,
 * not the backend's `description`, which is English-only.
 */
export function describeProvenance(p: SongProvenance): ProvenanceCopy {
  const base = provenanceVerdictLabel(p.verdict);
  const showCutoff =
    p.cutoff_hz != null && (p.verdict === "authentic" || p.verdict === "suspected_lossy");
  // First-strong isolates keep the left-to-right "~21.0 kHz" run from pulling
  // the parentheses out of place in right-to-left locales; invisible elsewhere.
  // The no-break space keeps that run on one line, since a wrap inside it reorders too.
  const label = showCutoff ? `${base} (\u2068~${khz(p.cutoff_hz!)}\u00a0kHz\u2069)` : base;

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
