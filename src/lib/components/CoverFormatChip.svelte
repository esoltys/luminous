<!--
  @component
  The file format of a song with no cover art, shown over its generated cover (#3298). Fills the
  nearest positioned parent, and hides itself on a cover too narrow to read it on.
-->
<script lang="ts" module>
  import type { FileType } from "../types";

  // Short enough to fit a 44px cover. `null` is not a file format worth naming.
  const LABELS: Record<FileType, string | null> = {
    UNKNOWN: null,
    STREAM: null,
    MP3: "MP3",
    FLAC: "FLAC",
    OGG_FLAC: "FLAC",
    OGG_VORBIS: "OGG",
    OGG_OPUS: "OPUS",
    OGG_SPEEX: "SPX",
    AAC: "AAC",
    ALAC: "ALAC",
    AIFF: "AIFF",
    WAV: "WAV",
    WAV_PACK: "WV",
    MPC: "MPC",
    TRUE_AUDIO: "TTA",
    APE: "APE",
    DSF: "DSD",
    DSDIFF: "DSD",
    ASF: "WMA",
  };

  /** The text the chip shows for a file type, or `null` when it shows none. */
  export function formatChipLabel(format: FileType | undefined): string | null {
    return format ? LABELS[format] : null;
  }
</script>

<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";

  let { format }: { format: FileType } = $props();

  let label = $derived(formatChipLabel(format));
</script>

{#if label}
  <div class="@container pointer-events-none absolute inset-0 flex items-end justify-center">
    <!-- A theme surface rather than a tint, so contrast never depends on the art's colour.
         Where `text-box` is supported the box is trimmed to the capitals, which centres them:
         a line box leaves room for descenders these labels never have. -->
    <span
      class="chip-neutral code-caps mb-[6%] hidden whitespace-nowrap rounded px-[0.3em] text-[length:clamp(9px,8cqw,20px)] font-bold leading-tight [text-box:trim-both_cap_alphabetic] supports-[text-box:trim-both_cap_alphabetic]:py-[0.35em] @min-[40px]:block"
    >
      <span class="sr-only">{`${i18n.t("playerBar.formatLabel")}: `}</span>{label}
    </span>
  </div>
{/if}
