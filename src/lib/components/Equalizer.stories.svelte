<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Equalizer from "./Equalizer.svelte";

  // The panel reads every setting from the backend, so each story answers the
  // settings commands through `parameters.ipc`; the stories differ only in the
  // equalizer mode and the crossfade mode they start from.
  const CURVE_SAMPLES = 96;

  function replies(
    options: {
      mode?: "graphic10" | "parametric";
      crossfade?: "off" | "crossfade" | "automix";
    } = {},
  ) {
    return {
      get_equalizer_state: {
        enabled: true,
        mode: options.mode ?? "graphic10",
        preamp: -1.5,
        gains: [4, 3, 1, -1, -2, -1, 1, 3, 3.5, 3.5],
        parametric: [
          { kind: "low_shelf", freq: 80, gain_db: 3, q: 0.7, enabled: true },
          { kind: "peak", freq: 1000, gain_db: -2, q: 1.2, enabled: true },
          { kind: "high_shelf", freq: 8000, gain_db: 2.5, q: 0.7, enabled: true },
        ],
        active_preset: null,
      },
      list_eq_presets: { builtin: ["Flat", "Rock", "Pop"], user: [] },
      get_eq_preset_previews: [],
      get_parametric_response: Array.from({ length: CURVE_SAMPLES }, () => 0),
      get_loudness_settings: {
        enabled: false,
        target_lufs: -18,
        mode: "track",
        fallback_gain_db: -6,
      },
      get_fade_settings: {
        fade_pause_enabled: true,
        fade_pause_duration_ms: 300,
        crossfade_auto_mode: options.crossfade ?? "off",
        crossfade_auto_duration_secs: 4,
        crossfade_suppress_same_album: true,
      },
      get_audio_setting_ranges: {
        target_lufs: { min: -23, max: -9 },
        fallback_gain_db: { min: -12, max: 0 },
        fade_pause_duration_ms: { min: 0, max: 1000 },
        crossfade_auto_duration_secs: { min: 0, max: 8 },
        eq: {
          freq: { min: 20, max: 20000 },
          gain_db: { min: -12, max: 12 },
          q: { min: 0.1, max: 10 },
          preamp: { min: -12, max: 12 },
          max_bands: 20,
          min_bands: 1,
        },
      },
      get_loudness_analysis_progress: { remaining: 0, total: 0 },
      get_active_output_device_name: "USB DAC",
    };
  }

  const { Story } = defineMeta({
    title: "Settings/Equalizer",
    component: Equalizer,
    parameters: { layout: "fullscreen", ipc: replies() },
  });
</script>

<Story name="Graphic" />
<Story name="Parametric" parameters={{ ipc: replies({ mode: "parametric" }) }} />
<Story name="Crossfade" parameters={{ ipc: replies({ crossfade: "crossfade" }) }} />
<Story name="Automix" parameters={{ ipc: replies({ crossfade: "automix" }) }} />
