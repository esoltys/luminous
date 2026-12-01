import type { FishLadderScorer } from "../visualizers/fishLadderEngine";

/**
 * In-memory session scoreboard for the Salmon Run visualizer.
 * Survives track changes, preset switches, and leaving/re-entering the immersive stage,
 * and resets to zero when the app restarts.
 */
class SalmonRunScoreStore {
  salmon = $state(0);
  bears = $state(0);

  record(scorer: FishLadderScorer): void {
    if (scorer === "salmon") this.salmon++;
    else this.bears++;
  }

  reset(): void {
    this.salmon = 0;
    this.bears = 0;
  }
}

export const salmonRunScore = new SalmonRunScoreStore();
