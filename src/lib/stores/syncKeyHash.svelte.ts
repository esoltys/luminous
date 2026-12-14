import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";

/** How many local songs are still waiting for background `sync_key` hashing (#2880),
 *  so Settings → Sources can explain the disk/network activity. Fed by the initial
 *  count plus `"sync-key-hash-progress"` events. */
class SyncKeyHashStore {
  remaining = $state(0);
  total = $state(0);
  private initialized = false;
  private events = createEventScope(import.meta.hot);

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    try {
      const progress = await invoke<{ remaining: number; total: number }>(
        "get_sync_key_hash_progress",
      );
      this.remaining = progress.remaining;
      this.total = progress.total;
    } catch (e) {
      console.error("Failed to load sync_key hashing progress:", e);
    }

    await this.events.listen<{ remaining: number; total: number }>(
      "sync-key-hash-progress",
      (event) => {
        this.remaining = event.payload.remaining;
        this.total = event.payload.total;
      },
    );
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
    this.initialized = false;
  }
}

export const syncKeyHashStore = new SyncKeyHashStore();
