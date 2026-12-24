<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import AudioPipelineStages from "./AudioPipelineStages.svelte";
  import type { AudioPipelineInfo } from "../types";

  const pipeline: AudioPipelineInfo = {
    quality_tier: "hq",
    input_source: "collection",
    input_format: "FLAC",
    input_codec: "flac",
    input_sample_rate: 44_100,
    input_bit_depth: 16,
    input_channels: 2,
    decoder_name: "Symphonia FLAC decoder",
    headroom: "32-bit float PCM",
    loudness_source: "disabled",
    eq_enabled: false,
    eq_active_bands_count: 0,
    limiter: "-1.0 dBTP True Peak limiter",
    output_sample_rate: 44_100,
    output_channels: 2,
    output_format: "16-bit integer PCM",
    output_device_name: "USB DAC",
    output_backend: "WASAPI Exclusive",
    output_bypasses_mixer: true,
    output_fell_back: false,
    output_hardware_volume: true,
  };

  const { Story } = defineMeta({
    title: "Playback/AudioPipelineStages",
    component: AudioPipelineStages,
    args: { pipeline, class: "w-[320px]" },
  });
</script>

<Story name="Playing" />
<Story
  name="Beat-matched transition"
  args={{
    pipeline: {
      ...pipeline,
      upcoming_transition: { style: "blend", outgoing_bpm: 120, incoming_bpm: 124 },
    },
  }}
/>
<Story
  name="Plain crossfade next"
  args={{ pipeline: { ...pipeline, upcoming_transition: { style: "crossfade" } } }}
/>
<Story
  name="Filter fade next"
  args={{ pipeline: { ...pipeline, upcoming_transition: { style: "filter_fade" } } }}
/>
