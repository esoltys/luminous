import { describe, it, expect } from "vitest";
import { inlineResizeDelta, isElementRtl } from "./rtl";

describe("rtl helpers", () => {
  it("computes signed resize delta for start- and end-anchored panels in LTR and RTL", () => {
    // Dragging pointer right (+25px):
    expect(inlineResizeDelta(25, "start", false)).toBe(25);
    expect(inlineResizeDelta(25, "start", true)).toBe(-25);
    expect(inlineResizeDelta(25, "end", false)).toBe(-25);
    expect(inlineResizeDelta(25, "end", true)).toBe(25);

    // Dragging pointer left (-25px):
    expect(inlineResizeDelta(-25, "start", false)).toBe(-25);
    expect(inlineResizeDelta(-25, "start", true)).toBe(25);
    expect(inlineResizeDelta(-25, "end", false)).toBe(25);
    expect(inlineResizeDelta(-25, "end", true)).toBe(-25);
  });

  it("detects element direction via computed style", () => {
    const el = document.createElement("div");
    document.body.appendChild(el);
    expect(isElementRtl(el)).toBe(false);
    el.style.direction = "rtl";
    expect(isElementRtl(el)).toBe(true);
    el.remove();
  });
});
