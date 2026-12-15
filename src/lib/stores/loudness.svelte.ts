import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";

/** Shared across Equalizer (settings UI) and SettingsSources (background-activity
 *  notice) so both reflect the same enabled/remaining state without each
 *  polling separately or registering its own "loudness-analysis-progress"
 *  listener. */
class LoudnessStore {
  enabled = $state(false);
  analysisRemaining = $state(0);
  analysisTotal = $state(0);
  /**
   * The Loudness Normalization target level in LUFS (the backend default until loaded). The
   * Equalizer's Target Level knob binds to it, so it is the one copy the VU meter also reads.
   */
  targetLufs = $state(-16);
  private initialized = false;
  private events = createEventScope(import.meta.hot);

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    await this.loadSettings();

    try {
      const progress = await invoke<{ remaining: number; total: number }>(
        "get_loudness_analysis_progress",
      );
      this.analysisRemaining = progress.remaining;
      this.analysisTotal = progress.total;
    } catch (e) {
      console.error("Failed to load loudness analysis progress:", e);
    }

    try {
      await Promise.all([
        this.events.listen<{ remaining: number; total: number }>(
          "loudness-analysis-progress",
          (event) => {
            this.analysisRemaining = event.payload.remaining;
            this.analysisTotal = event.payload.total;
          },
        ),
        this.events.listen("loudness-changed", () => {
          void this.loadSettings();
        }),
      ]);
    } catch {
      // Event listener unavailable in non-Tauri test environments
    }
  }

  private async loadSettings() {
    try {
      const settings = await invoke<{ enabled: boolean; target_lufs: number }>(
        "get_loudness_settings",
      );
      this.enabled = settings.enabled;
      this.targetLufs = settings.target_lufs;
    } catch (e) {
      console.error("Failed to load loudness settings:", e);
    }
  }

  setEnabled(enabled: boolean) {
    this.enabled = enabled;
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
    this.initialized = false;
  }
}

export const loudnessStore = new LoudnessStore();
