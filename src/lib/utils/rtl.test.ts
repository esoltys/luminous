import { describe, it, expect } from "vitest";
import {
  inlineArrowResizeStep,
  inlineResizeDelta,
  isElementRtl,
  sliderArrowDirection,
} from "./rtl";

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

  it("maps ArrowLeft/ArrowRight to signed resize steps and ignores other keys", () => {
    expect(inlineArrowResizeStep("ArrowRight", 10, "start", false)).toBe(10);
    expect(inlineArrowResizeStep("ArrowRight", 10, "start", true)).toBe(-10);
    expect(inlineArrowResizeStep("ArrowLeft", 10, "end", false)).toBe(10);
    expect(inlineArrowResizeStep("ArrowLeft", 10, "end", true)).toBe(-10);
    expect(inlineArrowResizeStep("ArrowUp", 10, "start", false)).toBe(0);
  });

  it("steps a slider up with Up and the reading-direction arrow, as a native slider does", () => {
    expect(sliderArrowDirection("ArrowUp", false)).toBe(1);
    expect(sliderArrowDirection("ArrowUp", true)).toBe(1);
    expect(sliderArrowDirection("ArrowDown", true)).toBe(-1);
    expect(sliderArrowDirection("ArrowRight", false)).toBe(1);
    expect(sliderArrowDirection("ArrowRight", true)).toBe(-1);
    expect(sliderArrowDirection("ArrowLeft", false)).toBe(-1);
    expect(sliderArrowDirection("ArrowLeft", true)).toBe(1);
    expect(sliderArrowDirection("Home", false)).toBe(0);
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
