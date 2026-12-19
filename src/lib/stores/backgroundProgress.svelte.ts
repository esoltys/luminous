import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";

interface BackgroundProgress {
  remaining: number;
  total: number;
  /** Songs the task tried and could not read; absent for tasks that don't record them. */
  unreadable?: number;
}

/**
 * Tracks `(remaining, total, unreadable)` for a background library-reading task, seeded by an initial
 * IPC query and updated live from backend progress events.
 */
export class BackgroundProgressStore {
  remaining = $state(0);
  total = $state(0);
  unreadable = $state(0);
  private initialized = false;
  private events = createEventScope(import.meta.hot);

  constructor(
    private readonly command: string,
    private readonly eventName: string,
    private readonly label: string,
  ) {}

  async init() {
    if (this.initialized) return;
    this.initialized = true;

    try {
      const progress = await invoke<BackgroundProgress>(this.command);
      this.apply(progress);
    } catch (e) {
      console.error(`Failed to load ${this.label} progress:`, e);
    }

    await this.events.listen<BackgroundProgress>(this.eventName, (event) => {
      this.apply(event.payload);
    });
  }

  private apply(progress: BackgroundProgress) {
    this.remaining = progress.remaining;
    this.total = progress.total;
    this.unreadable = progress.unreadable ?? 0;
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
    this.initialized = false;
  }
}
