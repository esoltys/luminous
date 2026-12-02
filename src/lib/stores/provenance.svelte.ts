import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createEventScope } from "../utils/eventScope";
import type { ProvenanceVerdict, SongProvenance } from "../types";
import { tasksStore } from "./tasks.svelte";
import { i18n } from "./i18n.svelte";
import { TOAST_DURATION_MS } from "../constants";

/**
 * Lossless provenance results for the library (#1373).
 *
 * `verdicts` holds every analyzed song's verdict, loaded at startup, for list
 * views that only need a badge. `details` holds full results (cutoff, bit
 * depth, staleness) for songs a detail view asked about via `load`. Both stay
 * current from `song-provenance-changed`, so callers never re-fetch.
 */
export class ProvenanceStore {
  verdicts = $state<Map<number, ProvenanceVerdict>>(new Map());
  details = $state<Map<number, SongProvenance>>(new Map());
  private requested = new Set<number>();
  private events = createEventScope(import.meta.hot);
  private initPromise: Promise<void> | null = null;

  constructor() {
    this.init();
  }

  init(): Promise<void> {
    if (this.initPromise) return this.initPromise;
    this.initPromise = (async () => {
      try {
        const records = await invoke<Record<string, ProvenanceVerdict>>("get_provenance_verdicts");
        const map = new Map<number, ProvenanceVerdict>();
        if (records) {
          for (const [idStr, verdict] of Object.entries(records)) {
            map.set(Number(idStr), verdict);
          }
        }
        this.verdicts = map;
      } catch (err) {
        console.warn("Failed to load provenance verdicts:", err);
      }

      try {
        await this.events.listen<SongProvenance>("song-provenance-changed", (event) => {
          if (event?.payload?.song_id) this.record(event.payload);
        });
      } catch (err) {
        console.warn("Failed to listen for song-provenance-changed:", err);
      }
    })();
    return this.initPromise;
  }

  async verifySongs(songIds: number[], contextName?: string | null): Promise<number> {
    const validIds = songIds.filter((id) => Number.isFinite(id) && id > 0);
    if (validIds.length === 0) return 0;

    const taskId = `provenance-${Date.now()}`;
    const total = validIds.length;

    const startLabel = i18n.t(
      "collection.verifyingAuthenticity",
      {},
      "Verifying audio authenticity...",
    );

    tasksStore.startTask({
      id: taskId,
      label: startLabel,
      total,
      contextName: contextName ?? undefined,
    });

    let unlisten: (() => void) | undefined;
    try {
      unlisten = await listen<{ current: number; total: number }>(
        "provenance-progress",
        (event) => {
          if (event?.payload && typeof event.payload.current === "number") {
            tasksStore.updateTask(taskId, {
              current: event.payload.current,
              total: event.payload.total,
            });
          }
        },
      );

      const count = await invoke<number>("analyze_songs_provenance", { songIds: validIds });

      const completeLabel = i18n.t(
        "collection.verifyAuthenticityComplete",
        {},
        "Audio authenticity verification complete",
      );

      tasksStore.completeTask(taskId, completeLabel, TOAST_DURATION_MS);
      return count;
    } catch (err: any) {
      console.error("Provenance verification failed:", err);
      tasksStore.failTask(taskId, err?.toString() || "Audio authenticity verification failed");
      throw err;
    } finally {
      unlisten?.();
    }
  }

  /**
   * Fetches the cached full result for `songId` into `details`, once per song;
   * later results arrive by event. A song never analyzed stays absent. Call it
   * from an effect, then read `getDetails` reactively.
   */
  async load(songId: number): Promise<void> {
    if (this.requested.has(songId)) return;
    this.requested.add(songId);
    try {
      const res = await invoke<SongProvenance | null>("get_song_provenance", { songId });
      // A fresh analysis may have landed by event while this was in flight.
      if (res && !this.details.has(songId)) this.record(res);
    } catch (err) {
      this.requested.delete(songId);
      console.warn("Failed to load provenance details:", err);
    }
  }

  getDetails(songId: number): SongProvenance | undefined {
    return this.details.get(songId);
  }

  private record(p: SongProvenance) {
    const verdicts = new Map(this.verdicts);
    verdicts.set(p.song_id, p.verdict);
    this.verdicts = verdicts;
    const details = new Map(this.details);
    details.set(p.song_id, p);
    this.details = details;
  }

  getVerdict(songId: number): ProvenanceVerdict | undefined {
    return this.verdicts.get(songId);
  }

  isVerified(songId: number): boolean {
    return this.verdicts.has(songId);
  }

  dispose() {
    this.events.dispose();
    this.initPromise = null;
    this.requested.clear();
  }
}

export const provenanceStore = new ProvenanceStore();
