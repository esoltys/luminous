/**
 * A spectrogram's history: a ring of columns, one per detail frame, with one byte per cell
 * (0 silent, 255 full scale), so a renderer can color it through a 256-entry table.
 */
export class SpectrogramEngine {
  private readonly cells: Uint8Array;
  private written = 0;

  constructor(
    readonly columns: number,
    readonly rows: number,
  ) {
    this.cells = new Uint8Array(columns * rows);
  }

  /** Columns ever pushed. Column `i` lives in ring slot `i % columns` until it is overwritten. */
  get count(): number {
    return this.written;
  }

  /**
   * Appends one column from `levels` (in [0, 1], lowest frequency first), overwriting the
   * oldest once full. More levels than rows are merged keeping the loudest, so a thin tone
   * survives in a short view. An empty frame adds nothing.
   */
  push(levels: readonly number[]): void {
    const n = levels.length;
    if (n === 0) return;
    const start = (this.written % this.columns) * this.rows;
    for (let row = 0; row < this.rows; row++) {
      const from = Math.floor((row * n) / this.rows);
      const to = Math.max(from + 1, Math.floor(((row + 1) * n) / this.rows));
      let loudest = 0;
      for (let i = from; i < to; i++) loudest = Math.max(loudest, levels[i]);
      this.cells[start + row] = Math.round(Math.min(1, loudest) * 255);
    }
    this.written++;
  }

  /** The level of `row` (0 = lowest) in column `i`; 0 where nothing was pushed. */
  level(i: number, row: number): number {
    return this.cells[(i % this.columns) * this.rows + row];
  }
}
