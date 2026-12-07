import { describe, it, expect } from "vitest";
import { computePopoverGeometry, type PopoverPlacementInput } from "./popoverPlacement";

const viewport = { width: 1000, height: 800, bottomLimit: 780 };
const at = (left: number, top: number, w = 40, h = 24) => ({
  left,
  right: left + w,
  top,
  bottom: top + h,
});

function geo(over: Partial<PopoverPlacementInput>) {
  return computePopoverGeometry({
    rect: at(480, 100),
    widthPx: 300,
    placement: "bottom",
    rtl: false,
    viewport,
    minSpacePx: 240,
    ...over,
  });
}

describe("computePopoverGeometry", () => {
  it("opens below and centres on the anchor", () => {
    const g = geo({});
    expect(g.placement).toBe("bottom");
    expect(g.top).toBe(100 + 24 + 8);
    expect(g.left).toBe(500 - 150);
  });

  it("flips above when the preferred side is too tight and the other has more room", () => {
    const g = geo({ rect: at(480, 700) });
    expect(g.placement).toBe("top");
    expect(g.bottom).toBe(800 - 700 + 8);
  });

  it("keeps the preferred side when the other has no more room", () => {
    const g = geo({
      rect: at(480, 20),
      viewport: { ...viewport, height: 400, bottomLimit: 390 },
      minSpacePx: 500,
    });
    expect(g.placement).toBe("bottom");
  });

  it("stays inside the window horizontally", () => {
    expect(geo({ rect: at(0, 100) }).left).toBe(10);
    expect(geo({ rect: at(960, 100) }).left).toBe(1000 - 300 - 10);
  });

  it("caps the height at the room on the chosen side, never the dock", () => {
    const g = geo({ rect: at(480, 100) });
    expect(g.maxHeight).toBe(780 - (124 + 8));
  });

  it("maps start and end to the inline sides, swapped in RTL", () => {
    expect(geo({ placement: "end", rect: at(300, 100) }).left).toBe(340 + 8);
    expect(geo({ placement: "end", rtl: true, rect: at(600, 100) }).left).toBe(600 - 8 - 300);
    expect(geo({ placement: "start", rect: at(600, 100) }).left).toBe(600 - 8 - 300);
  });

  it("flips an inline placement when it would not fit", () => {
    const g = geo({ placement: "end", rect: at(900, 100) });
    expect(g.placement).toBe("left");
    expect(g.left).toBe(900 - 8 - 300);
  });

  it("hugs the bottom of a low anchor and the top of a high one", () => {
    const low = geo({ placement: "end", rect: at(100, 700) });
    expect(low.top).toBeUndefined();
    expect(low.bottom).toBe(800 - 724);
    expect(low.maxHeight).toBe(800 - 76 - 10);
    const high = geo({ placement: "end", rect: at(100, 50) });
    expect(high.bottom).toBeUndefined();
    expect(high.top).toBe(50);
  });
});
