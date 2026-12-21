import { describe, expect, it } from "vitest";
import { createDrawSchedule } from "./drawSchedule";

/** Draw times over `seconds` of animation frames at `hz`, each up to `jitterMs` early or late. */
function drawTimes(fps: number, hz: number, seconds = 10, jitterMs = 1): number[] {
  const due = createDrawSchedule(fps);
  const times: number[] = [];
  for (let i = 0; i < hz * seconds; i++) {
    const now = 1000 + (i * 1000) / hz + Math.sin(i * 7.3) * jitterMs;
    if (due(now)) times.push(now);
  }
  return times;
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
    expect(drawTimes(fps, hz).length / 10).toBeCloseTo(fps, 0);
  });

  it("draws every frame of a display slower than the cap", () => {
    expect(drawTimes(60, 50).length).toBe(500);
  });

  it("draws once after a gap, without catching up", () => {
    const due = createDrawSchedule(30);
    expect(due(1000)).toBe(true);
    expect(due(9000)).toBe(true);
    expect(due(9016)).toBe(false);
    expect(due(9033)).toBe(true);
  });
});
