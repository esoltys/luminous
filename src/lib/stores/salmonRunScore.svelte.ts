import type { FishLadderScorer } from "../visualizers/fishLadderEngine";

export type SalmonRunWinner = "salmon" | "bears";

const WINNER_CELEBRATION_MS = 2400;

/**
 * In-memory song-scoped scoreboard for the Salmon Run visualizer.
 * Persists for the duration of the current song (across preset switches and leaving/re-entering
 * the immersive stage), resets when the next track begins, and briefly celebrates the winner
 * of the previous song when it finishes with a non-tied score.
 */
class SalmonRunScoreStore {
  salmon = $state(0);
  bears = $state(0);
  winner = $state<SalmonRunWinner | null>(null);

  private trackKey: string | null = null;
  private winnerTimer: ReturnType<typeof setTimeout> | null = null;

  syncTrack(key: string): void {
    if (key === this.trackKey) return;
    if (this.trackKey !== null) {
      const winner: SalmonRunWinner | null =
        this.salmon > this.bears ? "salmon" : this.bears > this.salmon ? "bears" : null;
      this.salmon = 0;
      this.bears = 0;
      this.showWinner(winner);
    }
    this.trackKey = key;
  }

  record(scorer: FishLadderScorer): void {
    if (scorer === "salmon") this.salmon++;
    else this.bears++;
  }

  reset(): void {
    this.salmon = 0;
    this.bears = 0;
    this.clearWinner();
  }

  private showWinner(winner: SalmonRunWinner | null): void {
    this.clearWinner();
    if (!winner) return;
    this.winner = winner;
    this.winnerTimer = setTimeout(() => {
      this.winner = null;
      this.winnerTimer = null;
    }, WINNER_CELEBRATION_MS);
  }

  private clearWinner(): void {
    if (this.winnerTimer !== null) {
      clearTimeout(this.winnerTimer);
      this.winnerTimer = null;
    }
    this.winner = null;
  }
}

export const salmonRunScore = new SalmonRunScoreStore();
