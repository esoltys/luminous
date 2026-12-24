<script lang="ts">
  import type { AudioPipelineInfo, LoudnessGainSource, UpcomingTransition } from "../types";
  import { i18n, formatNumber } from "../stores/i18n.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { PLAYBACK_SPEED_NORMAL, formatPlaybackSpeed } from "../playbackSpeed";
  import {
    CpuIcon as Cpu,
    SlidersIcon as Sliders,
    SpeakerHighIcon as Speaker,
    SparkleIcon as Sparkles,
    ArrowsMergeIcon as Merge,
  } from "phosphor-svelte";

  interface Props {
    pipeline: AudioPipelineInfo | null;
    class?: string;
  }

  let { pipeline, class: className = "" }: Props = $props();

  /** The backend reports the EQ mode as an English string; show the localized name. */
  function eqModeLabel(mode?: string): string {
    if (mode === "Parametric") return i18n.t("equalizer.modeParametric", {}, "Parametric");
    if (mode === "10-band Graphic")
      return i18n.t("audioPipeline.eqModeGraphic", {}, "10-band graphic");
    return mode || i18n.t("common.active", {}, "Active");
  }

  const LOUDNESS_SOURCE_KEYS: Record<LoudnessGainSource, string> = {
    disabled: "audioPipeline.normalizationDisabled",
    analyzed: "playerBar.loudnessSourceAnalyzed",
    replay_gain: "playerBar.loudnessSourceReplayGain",
    dynamic_range_log: "playerBar.loudnessSourceDynamicRangeLog",
    fallback: "playerBar.loudnessSourceFallback",
  };

  function loudnessSourceLabel(source: LoudnessGainSource): string {
    return i18n.t(LOUDNESS_SOURCE_KEYS[source], {}, source);
  }

  function formatChannels(channels?: number): string {
    if (!channels) return i18n.t("audioPipeline.channelsStereo");
    if (channels === 1) return i18n.t("audioPipeline.channelsMono");
    if (channels === 2) return i18n.t("audioPipeline.channelsStereo");
    return i18n.t("audioPipeline.channelsCount", { count: channels });
  }

  function formatSampleRate(rate?: number): string {
    if (!rate) return "—";
    const digits = rate % 1000 === 0 ? 0 : 1;
    return `${formatNumber(rate / 1000, { minimumFractionDigits: digits, maximumFractionDigits: digits })} ${i18n.t("units.khz")}`;
  }

  function getQualityTierLabel(tier: string): string {
    switch (tier) {
      case "hi-res":
        return i18n.t("audioPipeline.tierHiRes", {}, "Hi-Res audio");
      case "hq":
        return i18n.t("audioPipeline.tierHq", {}, "High quality");
      case "sq":
        return i18n.t("audioPipeline.tierSq", {}, "Standard quality");
      case "lq":
      default:
        return i18n.t("audioPipeline.tierLq", {}, "Low quality");
    }
  }

  // The backend sets `resample_rate` (to the output rate) exactly when the
  // track's rate differs from the device's.
  let resampled = $derived(!!pipeline?.resample_rate);

  // Untouched by Luminous: no EQ, normalization, resampling or speed change (#2142).
  let unprocessed = $derived(
    !!pipeline &&
      !pipeline.eq_enabled &&
      pipeline.loudness_source === "disabled" &&
      !resampled &&
      playerStore.playbackSpeed === PLAYBACK_SPEED_NORMAL,
  );
  // Volume is neutral if handled in device hardware or set to 100% in software.
  let volumeNeutral = $derived(
    !!pipeline?.output_hardware_volume || Math.abs((playerStore.volume ?? 1) - 1.0) < 0.001,
  );
  // Bit-perfect also needs an output with no system mixer after Luminous, and no software gain.
  let isBitPerfect = $derived(unprocessed && !!pipeline?.output_bypasses_mixer && volumeNeutral);
  let sharedMixer = $derived(!pipeline?.output_bypasses_mixer);

  const TRANSITION_STYLE_KEYS = {
    blend: "audioPipeline.transitionBlend",
    filter_fade: "audioPipeline.transitionFilterFade",
    crossfade: "audioPipeline.transitionCrossfade",
  } as const;

  /** The two tempos of a matched transition, as "120 → 124 BPM"; null when none were matched. */
  function transitionTempos(t: UpcomingTransition): string | null {
    if (t.outgoing_bpm == null || t.incoming_bpm == null) return null;
    const bpm = (v: number) => formatNumber(v, { maximumFractionDigits: 0 });
    return i18n.t("audioPipeline.transitionTempos", {
      from: bpm(t.outgoing_bpm),
      to: bpm(t.incoming_bpm),
    });
  }
</script>

<div class={`space-y-4 select-text ${className}`}>
  {#if !pipeline}
    <div class="text-xs text-brand-text-primary py-4 text-center">
      {i18n.t("playerBar.noSongPlaying")}
    </div>
  {:else}
    <!-- Stage 1: Input -->
    <div>
      <div class="flex items-center justify-between gap-2 mb-2">
        <div class="label-heading flex items-center gap-1.5 text-brand-text-primary">
          <Cpu class="w-3.5 h-3.5 text-brand-text-primary" />
          <span>{i18n.t("audioPipeline.stageInput", {}, "Input")}</span>
        </div>
        <span
          class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full"
        >
          {getQualityTierLabel(pipeline.quality_tier)}
        </span>
      </div>

      <div
        class="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs bg-brand-main p-2.5 rounded-lg border border-brand-border/30"
      >
        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.codec", {}, "Codec")}
          </span>
          <span class="text-brand-text-primary font-semibold code-caps">
            {pipeline.input_format}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.bitrate", {}, "Bitrate")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {pipeline.input_bitrate_kbps ? `${pipeline.input_bitrate_kbps} kbps` : "—"}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.sampleRate", {}, "Sample rate")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {formatSampleRate(pipeline.input_sample_rate)}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.bitDepth", {}, "Bit depth")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {pipeline.input_bit_depth ? `${pipeline.input_bit_depth}-bit` : "16-bit / lossy"}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.channels", {}, "Channels")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {formatChannels(pipeline.input_channels)}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.decoder", {}, "Decoder")}
          </span>
          <span class="text-brand-text-primary font-semibold wrap-anywhere">
            {pipeline.decoder_name}
          </span>
          {#if pipeline.input_aac_core_only}
            <span class="label-small text-brand-text-secondary mt-0.5">
              {i18n.t("audioPipeline.aacCoreOnly", {}, "Half-rate AAC core only (reduced quality)")}
            </span>
          {/if}
        </div>
      </div>
    </div>

    <!-- Stage 2: Processing (DSP & Effects) -->
    <div>
      <div class="flex items-center justify-between gap-2 mb-2">
        <div class="label-heading flex items-center gap-1.5 text-brand-text-primary">
          <Sliders class="w-3.5 h-3.5 text-brand-text-primary" />
          <span>{i18n.t("audioPipeline.stageProcessing", {}, "Processing")}</span>
        </div>
        {#if isBitPerfect}
          <span
            class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full flex items-center gap-1"
          >
            <Sparkles class="w-2.5 h-2.5 text-brand-text-primary" />
            {i18n.t("audioPipeline.bitPerfect", {}, "Bit-perfect")}
          </span>
        {:else if !unprocessed || !volumeNeutral}
          <span
            class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full"
          >
            {i18n.t("audioPipeline.processed", {}, "Processed")}
          </span>
        {/if}
      </div>

      <div
        class="grid grid-cols-1 gap-2 text-xs bg-brand-main p-2.5 rounded-lg border border-brand-border/30"
      >
        <!-- Equalizer -->
        <div class="flex items-center justify-between gap-2">
          <span class="text-brand-text-secondary font-medium">
            {i18n.t("audioPipeline.equalizer", {}, "Equalizer & DSP")}
          </span>
          <span class="font-semibold text-end text-brand-text-primary">
            {#if pipeline.eq_enabled}
              {const eqMode = $derived(eqModeLabel(pipeline.eq_mode))}
              {i18n.t(
                "audioPipeline.equalizerActive",
                { mode: eqMode, bands: pipeline.eq_active_bands_count },
                `${eqMode} (${pipeline.eq_active_bands_count} active)`,
              )}
            {:else}
              {i18n.t("audioPipeline.equalizerDisabled", {}, "Bypass / Disabled")}
            {/if}
          </span>
        </div>

        <!-- Volume Normalization -->
        <div class="flex items-center justify-between gap-2">
          <span class="text-brand-text-secondary font-medium">
            {i18n.t("audioPipeline.volumeNormalization", {}, "Volume normalization")}
          </span>
          <span class="font-semibold text-end text-brand-text-primary">
            {#if pipeline.loudness_source !== "disabled"}
              {const gain = $derived(pipeline.loudness_gain_db ?? 0)}
              {const formattedGain = $derived(
                `${gain >= 0 ? "+" : ""}${formatNumber(gain, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}`,
              )}
              {const source = $derived(loudnessSourceLabel(pipeline.loudness_source))}
              {i18n.t(
                "audioPipeline.normalizationGain",
                { gain: formattedGain, source },
                `${formattedGain} dB (${source})`,
              )}
            {:else}
              {i18n.t("audioPipeline.normalizationDisabled", {}, "Disabled")}
            {/if}
          </span>
        </div>

        <!-- Playback speed (#2142): a stretched signal is never bit-perfect -->
        {#if playerStore.playbackSpeed !== PLAYBACK_SPEED_NORMAL}
          <div class="flex items-center justify-between gap-2">
            <span class="text-brand-text-secondary font-medium">
              {i18n.t("playerBar.menuPlaybackSpeed")}
            </span>
            <span class="font-semibold text-end text-brand-text-primary">
              {formatPlaybackSpeed(playerStore.playbackSpeed)}
            </span>
          </div>
        {/if}

        <!-- Headroom / Bit-perfect note -->
        <div class="flex items-center justify-between gap-2">
          <span class="text-brand-text-secondary font-medium">
            {i18n.t("audioPipeline.headroom", {}, "Processing Mode")}
          </span>
          <span class="font-semibold text-end text-brand-text-primary">{pipeline.headroom}</span>
        </div>
      </div>
    </div>

    <!-- Stage 3: Output -->
    <div>
      <div class="flex items-center justify-between gap-2 mb-2">
        <div class="label-heading flex items-center gap-1.5 text-brand-text-primary">
          <Speaker class="w-3.5 h-3.5 text-brand-text-primary" />
          <span>{i18n.t("audioPipeline.stageOutput", {}, "Output")}</span>
        </div>
        {#if resampled}
          <span
            class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full"
          >
            {i18n.t("audioPipeline.resampled", {}, "Resampled")}
          </span>
        {:else if sharedMixer}
          <span
            class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full"
          >
            {i18n.t("audioPipeline.systemMixer", {}, "System mixer")}
          </span>
        {:else}
          <span
            class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full"
          >
            {i18n.t("audioPipeline.directRate", {}, "Direct rate")}
          </span>
        {/if}
      </div>

      <div
        class="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs bg-brand-main p-2.5 rounded-lg border border-brand-border/30"
      >
        <div class="col-span-2 flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.outputDevice", {}, "Device")}
          </span>
          <span class="text-brand-text-primary font-semibold wrap-anywhere">
            {pipeline.output_device_name || i18n.t("audioPipeline.defaultOutputDevice")}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.outputFormat", {}, "Format")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {formatSampleRate(pipeline.output_sample_rate)} / {pipeline.output_format}
          </span>
        </div>

        <div class="flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.channels", {}, "Channels")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {formatChannels(pipeline.output_channels)}
          </span>
        </div>

        <div class="col-span-2 flex flex-col pt-1 border-t border-brand-border/20">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.resampling", {}, "Resampling")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {#if resampled}
              {i18n.t(
                "audioPipeline.resamplingTo",
                { rate: formatSampleRate(pipeline.output_sample_rate) },
                `Resampled to ${formatSampleRate(pipeline.output_sample_rate)}`,
              )}
            {:else if sharedMixer}
              {i18n.t(
                "audioPipeline.resamplingSystemMixer",
                {},
                "None in Luminous; the system mixer may convert",
              )}
            {:else}
              {i18n.t("audioPipeline.resamplingDirect", {}, "Direct (no resampling)")}
            {/if}
          </span>
        </div>

        <div class="col-span-2 flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.outputBackend", {}, "Backend")}
          </span>
          <span class="text-brand-text-primary font-semibold">{pipeline.output_backend}</span>
        </div>

        <div class="col-span-2 flex flex-col">
          <span class="label-small text-brand-text-secondary">
            {i18n.t("audioPipeline.volumeMode", {}, "Volume control")}
          </span>
          <span class="text-brand-text-primary font-semibold">
            {#if pipeline.output_hardware_volume}
              {i18n.t("audioPipeline.volumeHardware", {}, "Hardware (bit-perfect)")}
            {:else}
              {i18n.t("audioPipeline.volumeSoftware", {}, "Software")}
            {/if}
          </span>
        </div>
      </div>
    </div>

    <!-- Upcoming transition (Automix and Crossfade) -->
    {#if pipeline.upcoming_transition}
      {const transition = $derived(pipeline.upcoming_transition)}
      {const tempos = $derived(transitionTempos(transition))}
      <div>
        <div class="flex items-center justify-between gap-2 mb-2">
          <div class="label-heading flex items-center gap-1.5 text-brand-text-primary">
            <Merge class="w-3.5 h-3.5 text-brand-text-primary" />
            <span>{i18n.t("audioPipeline.stageTransition")}</span>
          </div>
          <span
            class="label-small px-2 py-0.5 bg-brand-accent/15 text-brand-text-primary border border-brand-accent/30 rounded-full"
          >
            {i18n.t(TRANSITION_STYLE_KEYS[transition.style])}
          </span>
        </div>
        {#if tempos}
          <div
            class="text-xs bg-brand-main p-2.5 rounded-lg border border-brand-border/30 text-brand-text-primary font-semibold"
          >
            {tempos}
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>
