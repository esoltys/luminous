import { getPreset, listPresets } from "../visualizers/registry.svelte";
import type { VisualizerPreset } from "../visualizers/types";
import { appSettingsStore } from "./appSettings.svelte";

// Persisted in app_state via appSettingsStore (synced across PCs, #2922).
const STORAGE_KEY = "visualizer_preset";

/**
 * The selected visualizer preset, shared by the playbar mini-view and the immersive view.
 * Exported for tests, where a fresh instance stands in for a relaunch.
 */
export class VisualizerStore {
  // The id as saved, even if no such preset is registered right now (e.g. a pack that is
  // disabled): `preset` falls back to the default, and the choice comes back with the pack.
  private get selectedId(): string | null {
    return appSettingsStore.get(STORAGE_KEY) ?? null;
  }

  /** Bumped on every user switch, so the selector can flash the new name. */
  switchCount = $state(0);

  get preset(): VisualizerPreset {
    return getPreset(this.selectedId);
  }

  get presets(): readonly VisualizerPreset[] {
    return listPresets();
  }

  /** True when there is more than one preset to choose between. */
  get canSwitch(): boolean {
    return listPresets().length > 1;
  }

  /** The preset `step` places away from the current one, wrapping around the list. */
  neighbour(step: 1 | -1): VisualizerPreset {
    const list = listPresets();
    const i = list.indexOf(this.preset);
    return list[(i + step + list.length) % list.length];
  }

  select(id: string): void {
    const preset = getPreset(id);
    if (preset.id !== id || preset === this.preset) return;
    this.switchCount++;
    appSettingsStore.set(STORAGE_KEY, id);
  }

  /** Selects the next (`1`) or previous (`-1`) preset. */
  cycle(step: 1 | -1): void {
    this.select(this.neighbour(step).id);
  }
}

export const visualizerStore = new VisualizerStore();
