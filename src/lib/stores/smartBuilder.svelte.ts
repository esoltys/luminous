import type { QueuePopulationMode } from "../types";
import { navigationStore } from "./navigation.svelte";

type BuilderRule = { field: string; op: string; value: string };
type EditedPlaylist = { id: number; name: string; populationMode?: QueuePopulationMode };

/** What the Smart Playlist Builder modal is open on. */
class SmartBuilderStore {
  isOpen = $state(false);
  rules = $state<BuilderRule[]>([]);
  /** The playlist being edited; null when building a new one. */
  editing = $state<EditedPlaylist | null>(null);

  open(rules?: BuilderRule[], editing?: EditedPlaylist) {
    this.rules = rules || [];
    this.editing = editing ?? null;
    this.isOpen = true;
    navigationStore.activeTab = "playlists";
    navigationStore.playlistsSubTab = "custom";
  }

  close() {
    this.isOpen = false;
    this.rules = [];
    this.editing = null;
  }
}

export const smartBuilderStore = new SmartBuilderStore();
