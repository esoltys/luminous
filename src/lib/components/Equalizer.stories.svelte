<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Equalizer from "./Equalizer.svelte";

  const fade = {
    fade_pause_enabled: true,
    fade_pause_duration_ms: 300,
    crossfade_auto_mode: "off",
    crossfade_auto_duration_secs: 3,
    crossfade_suppress_same_album: true,
  };

  const ipc = (crossfade_auto_mode: string) => ({
    get_equalizer_state: {
      enabled: true,
      mode: "graphic10",
      preamp: 0,
      gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
      parametric: [],
    },
    list_eq_presets: { builtin: ["Flat"], user: [] },
    get_eq_preset_previews: [],
    get_loudness_settings: {
      enabled: false,
      target_lufs: -18,
      mode: "track",
      fallback_gain_db: -6,
    },
    get_loudness_analysis_progress: { remaining: 0, total: 0 },
    get_fade_settings: { ...fade, crossfade_auto_mode },
    get_audio_setting_ranges: {
      target_lufs: { min: -23, max: -9 },
      fallback_gain_db: { min: -12, max: 0 },
      fade_pause_duration_ms: { min: 0, max: 1000 },
      crossfade_auto_duration_secs: { min: 0, max: 16 },
      eq: {
        freq: { min: 20, max: 20000 },
        gain_db: { min: -12, max: 12 },
        q: { min: 0.1, max: 10 },
        preamp: { min: -12, max: 12 },
        max_bands: 20,
        min_bands: 1,
      },
    },
  });

  const { Story } = defineMeta({
    title: "Settings/Equalizer",
    component: Equalizer,
  });
</script>

<Story name="Crossfade off" parameters={{ ipc: ipc("off") }} />
<Story name="Automix" parameters={{ ipc: ipc("automix") }} />
