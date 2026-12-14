import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";

/**
 * Tracks `(remaining, total)` for a background library-reading task, seeded by an initial
 * IPC query and updated live from backend progress events.
 */
export class BackgroundProgressStore {
  remaining = $state(0);
  total = $state(0);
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
      const progress = await invoke<{ remaining: number; total: number }>(this.command);
      this.remaining = progress.remaining;
      this.total = progress.total;
    } catch (e) {
      console.error(`Failed to load ${this.label} progress:`, e);
    }

    await this.events.listen<{ remaining: number; total: number }>(this.eventName, (event) => {
      this.remaining = event.payload.remaining;
      this.total = event.payload.total;
    });
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
    this.initialized = false;
  }
}
