import { i18n } from "../stores/i18n.svelte";

export interface IntegrityIssueCopy {
  label: string;
  description: string;
}

interface IntegrityRule {
  prefixes: string[];
  code: string;
  warningOnly?: boolean;
  corruptOnly?: boolean;
}

const ISSUE_COPY_BY_CODE: Record<string, { labelKey: string; descKey: string }> = {
  checksum_mismatch: {
    labelKey: "curation.integrityMd5Label",
    descKey: "curation.integrityMd5Desc",
  },
  minor_truncation: {
    labelKey: "curation.integrityMinorTruncationLabel",
    descKey: "curation.integrityMinorTruncationDesc",
  },
  incomplete_file: {
    labelKey: "curation.integrityIncompleteFileLabel",
    descKey: "curation.integrityIncompleteFileDesc",
  },
  empty_file: {
    labelKey: "curation.integrityEmptyFileLabel",
    descKey: "curation.integrityEmptyFileDesc",
  },
  unrecognized_format: {
    labelKey: "curation.integrityUnrecognizedFormatLabel",
    descKey: "curation.integrityUnrecognizedFormatDesc",
  },
  no_playable_audio: {
    labelKey: "curation.integrityNoAudioLabel",
    descKey: "curation.integrityNoAudioDesc",
  },
  damaged_audio_data: {
    labelKey: "curation.integrityDamagedAudioLabel",
    descKey: "curation.integrityDamagedAudioDesc",
  },
  unreadable_stream: {
    labelKey: "curation.integrityUnreadableStreamLabel",
    descKey: "curation.integrityUnreadableStreamDesc",
  },
};

// Keep prefixes aligned with `crates/luminous-audio/src/source.rs` and
// `crates/luminous-analysis/src/integrity.rs` diagnostics.
const INTEGRITY_RULES: IntegrityRule[] = [
  { prefixes: ["FLAC MD5 checksum mismatch"], code: "checksum_mismatch" },
  { prefixes: ["Truncated "], code: "minor_truncation", warningOnly: true },
  { prefixes: ["Truncated "], code: "incomplete_file", corruptOnly: true },
  { prefixes: ["Empty audio file"], code: "empty_file" },
  { prefixes: ["Container or format probe failed"], code: "unrecognized_format" },
  { prefixes: ["Zero audio frames decoded"], code: "no_playable_audio" },
  {
    prefixes: ["Corrupt FLAC audio frame", "Corrupt audio frame", "Corrupt trailing audio frame"],
    code: "damaged_audio_data",
  },
  {
    prefixes: [
      "FLAC frame decode error",
      "Audio decode error",
      "FLAC stream packet error",
      "Audio stream packet error",
    ],
    code: "unreadable_stream",
  },
];

/**
 * Maps a structured backend `AudioIssueItem.issue_code` into a localized,
 * non-technical label and plain-language description.
 */
export function describeIntegrityCode(
  issueCode: string,
  errorDetail?: string | null,
): IntegrityIssueCopy {
  const rule = ISSUE_COPY_BY_CODE[issueCode];
  if (!rule) {
    return { label: errorDetail?.trim() || issueCode, description: "" };
  }
  return {
    label: i18n.t(rule.labelKey),
    description: i18n.t(rule.descKey),
  };
}

/**
 * Maps a raw backend `song_integrity.error_detail` diagnostic string into a
 * localized, non-technical label and inline plain-language description.
 *
 * Unrecognized strings fall back to displaying the raw detail as the label
 * with no extra description so future backend diagnostics still surface.
 */
export function describeIntegrityIssue(
  errorDetail: string,
  isWarning: boolean,
): IntegrityIssueCopy {
  const rule = INTEGRITY_RULES.find(
    (r) =>
      (!r.warningOnly || isWarning) &&
      (!r.corruptOnly || !isWarning) &&
      r.prefixes.some((prefix) => errorDetail.startsWith(prefix)),
  );
  if (!rule) {
    return { label: errorDetail, description: "" };
  }
  return describeIntegrityCode(rule.code, errorDetail);
}
