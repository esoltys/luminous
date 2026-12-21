import { describe, expect, it } from "vitest";
import { createDrawSchedule } from "./drawSchedule";

const SECONDS = 10;

/** Draws over `SECONDS` of animation frames at `hz`, each frame up to 1 ms early or late. */
function countDraws(fps: number, hz: number): number {
  const claimDraw = createDrawSchedule(fps);
  let draws = 0;
  for (let i = 0; i < hz * SECONDS; i++) {
    if (claimDraw(1000 + (i * 1000) / hz + Math.sin(i * 7.3))) draws++;
  }
  return draws;
}

describe("createDrawSchedule", () => {
  it.each([
    [30, 60],
    [30, 120],
    [30, 144],
    [60, 60],
    [60, 120],
    [60, 144],
    [45, 60],
  ])("averages %i draws a second at %i Hz", (fps, hz) => {
    expect(countDraws(fps, hz) / SECONDS).toBeCloseTo(fps, 0);
  });

  it("draws every frame of a display slower than the cap", () => {
    expect(countDraws(60, 50)).toBe(50 * SECONDS);
  });

  it("draws once after a gap, without catching up", () => {
    const claimDraw = createDrawSchedule(30);
    expect(claimDraw(1000)).toBe(true);
    expect(claimDraw(9000)).toBe(true);
    expect(claimDraw(9016)).toBe(false);
    expect(claimDraw(9033)).toBe(true);
  });
});
