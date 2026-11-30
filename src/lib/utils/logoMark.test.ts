import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  DISC_R,
  DOT_R,
  DOT_X,
  DOT_Y,
  MARK_CENTER,
  MARK_COLORS,
  RING_R,
  RING_WIDTH,
  RING_WIDTH_RANGE,
  SWOOSH_PATH,
  SWOOSH_SWELL,
  swooshDistance,
} from "./logoMark";

describe("logoMark (#2472)", () => {
  it("matches docs/luminous-mark.svg", () => {
    const svg = new DOMParser().parseFromString(
      readFileSync("docs/luminous-mark.svg", "utf-8"),
      "image/svg+xml",
    );
    const [disc, ring, dot] = [...svg.querySelectorAll("circle")];
    const attrs = (el: Element, names: string[]) => names.map((n) => el.getAttribute(n));

    expect(attrs(disc, ["cx", "r", "fill"])).toEqual([
      `${MARK_CENTER}`,
      `${DISC_R}`,
      MARK_COLORS.disc,
    ]);
    expect(attrs(ring, ["r", "stroke", "stroke-width"])).toEqual([
      `${RING_R}`,
      MARK_COLORS.ring,
      `${RING_WIDTH}`,
    ]);
    expect(attrs(dot, ["cx", "cy", "r", "fill"])).toEqual([
      `${DOT_X}`,
      `${DOT_Y}`,
      `${DOT_R}`,
      MARK_COLORS.dot,
    ]);
    expect(attrs(svg.querySelector("path")!, ["d", "fill"])).toEqual([
      SWOOSH_PATH,
      MARK_COLORS.swoosh,
    ]);
  });

  it("measures the distance to the swoosh, zero inside it", () => {
    // Its left side spans x = 28 to 42 at the mark's mid height.
    expect(swooshDistance(35, 100)).toBe(0);
    expect(swooshDistance(18, 100)).toBeCloseTo(10, 0);
    expect(swooshDistance(52, 100)).toBeCloseTo(10, 0);
    // The centre and the open right-hand side are outside it.
    expect(swooshDistance(MARK_CENTER, MARK_CENTER)).toBeGreaterThan(40);
    expect(swooshDistance(172, MARK_CENTER)).toBeGreaterThan(30);
  });

  it("keeps the widest ring clear of the swollen swoosh", () => {
    const ringInner = RING_R - RING_WIDTH_RANGE[1] / 2;
    for (let a = 0; a < 360; a++) {
      const x = MARK_CENTER + ringInner * Math.cos((a * Math.PI) / 180);
      const y = MARK_CENTER + ringInner * Math.sin((a * Math.PI) / 180);
      expect(swooshDistance(x, y)).toBeGreaterThan(SWOOSH_SWELL);
    }
  });
});
