import { BackgroundProgressStore } from "./backgroundProgress.svelte";

/** How many local songs are still waiting for background `sync_key` hashing (#2880),
 *  so Settings → Sources can explain the disk/network activity. Fed by the initial
 *  progress plus `"sync-key-hash-progress"` events. */
export const syncKeyHashStore = new BackgroundProgressStore(
  "get_sync_key_hash_progress",
  "sync-key-hash-progress",
  "sync_key hashing",
);
