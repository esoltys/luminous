import { describe, expect, it } from "vitest";
import {
  extendedSelection,
  isFromInnerControl,
  moveTarget,
  rowKeyIntent,
  scrollTopToReveal,
  toggledSelection,
} from "./rowKeyboard";

function key(k: string, init: KeyboardEventInit = {}) {
  return new KeyboardEvent("keydown", { key: k, ...init });
}

describe("rowKeyIntent", () => {
  it("maps navigation keys", () => {
    expect(rowKeyIntent(key("ArrowDown"))).toEqual({ type: "move", to: "next" });
    expect(rowKeyIntent(key("ArrowUp"))).toEqual({ type: "move", to: "prev" });
    expect(rowKeyIntent(key("Home"))).toEqual({ type: "move", to: "first" });
    expect(rowKeyIntent(key("End"))).toEqual({ type: "move", to: "last" });
    expect(rowKeyIntent(key("PageDown"))).toEqual({ type: "move", to: "pageDown" });
    expect(rowKeyIntent(key("PageUp"))).toEqual({ type: "move", to: "pageUp" });
  });

  it("maps activate, toggle and the context menu keys", () => {
    expect(rowKeyIntent(key("Enter"))).toEqual({ type: "activate" });
    expect(rowKeyIntent(key(" "))).toEqual({ type: "toggle" });
    expect(rowKeyIntent(key("ContextMenu"))).toEqual({ type: "menu" });
    expect(rowKeyIntent(key("F10", { shiftKey: true }))).toEqual({ type: "menu" });
    expect(rowKeyIntent(key("F10"))).toBeNull();
  });

  it("maps Shift+Arrow to extend and Alt+Arrow to reorder", () => {
    expect(rowKeyIntent(key("ArrowDown", { shiftKey: true }))).toEqual({
      type: "extend",
      to: "next",
    });
    expect(rowKeyIntent(key("ArrowUp", { altKey: true }))).toEqual({
      type: "reorder",
      direction: -1,
    });
    expect(rowKeyIntent(key("ArrowDown", { altKey: true }))).toEqual({
      type: "reorder",
      direction: 1,
    });
  });

  it("uses Left/Right on a horizontal axis", () => {
    expect(rowKeyIntent(key("ArrowRight"), { axis: "horizontal" })).toEqual({
      type: "move",
      to: "next",
    });
    expect(rowKeyIntent(key("ArrowDown"), { axis: "horizontal" })).toBeNull();
    expect(rowKeyIntent(key("ArrowLeft", { altKey: true }), { axis: "horizontal" })).toEqual({
      type: "reorder",
      direction: -1,
    });
  });

  it("accepts both axes in a card grid and mirrors Left/Right in RTL", () => {
    const both = { axis: "both" } as const;
    expect(rowKeyIntent(key("ArrowDown"), both)).toEqual({ type: "move", to: "next" });
    expect(rowKeyIntent(key("ArrowRight"), both)).toEqual({ type: "move", to: "next" });
    expect(rowKeyIntent(key("ArrowRight"), { axis: "both", rtl: true })).toEqual({
      type: "move",
      to: "prev",
    });
    expect(rowKeyIntent(key("ArrowLeft", { altKey: true }), { axis: "both", rtl: true })).toEqual({
      type: "reorder",
      direction: 1,
    });
  });

  it("leaves Ctrl and Meta chords and other keys alone", () => {
    expect(rowKeyIntent(key("a", { ctrlKey: true }))).toBeNull();
    expect(rowKeyIntent(key("ArrowDown", { metaKey: true }))).toBeNull();
    expect(rowKeyIntent(key("x"))).toBeNull();
    expect(rowKeyIntent(key("Home", { altKey: true }))).toBeNull();
  });
});

describe("moveTarget", () => {
  it("clamps to the list", () => {
    expect(moveTarget(0, "prev", 5, 10)).toBe(0);
    expect(moveTarget(4, "next", 5, 10)).toBe(4);
    expect(moveTarget(2, "first", 5, 10)).toBe(0);
    expect(moveTarget(2, "last", 5, 10)).toBe(4);
  });

  it("pages by one fewer than a screenful", () => {
    expect(moveTarget(0, "pageDown", 100, 10)).toBe(9);
    expect(moveTarget(50, "pageUp", 100, 10)).toBe(41);
  });

  it("returns -1 for an empty list", () => {
    expect(moveTarget(0, "next", 0, 10)).toBe(-1);
  });
});

describe("isFromInnerControl", () => {
  it("is true only when the target is not the row itself", () => {
    const row = document.createElement("div");
    const inner = document.createElement("button");
    row.appendChild(inner);
    const fromRow = key("Enter");
    Object.defineProperty(fromRow, "target", { value: row });
    Object.defineProperty(fromRow, "currentTarget", { value: row });
    const fromInner = key("Enter");
    Object.defineProperty(fromInner, "target", { value: inner });
    Object.defineProperty(fromInner, "currentTarget", { value: row });
    expect(isFromInnerControl(fromRow)).toBe(false);
    expect(isFromInnerControl(fromInner)).toBe(true);
  });
});

describe("scrollTopToReveal", () => {
  it("leaves a visible span alone", () => {
    expect(scrollTopToReveal(100, 300, 150, 200)).toBe(100);
  });

  it("scrolls up, clear of the sticky header", () => {
    expect(scrollTopToReveal(100, 300, 90, 140, 40)).toBe(50);
    expect(scrollTopToReveal(10, 300, 0, 49, 40)).toBe(0);
  });

  it("scrolls down just far enough", () => {
    expect(scrollTopToReveal(100, 300, 380, 430)).toBe(130);
  });
});

describe("selection helpers", () => {
  it("extendedSelection spans anchor to target in either direction", () => {
    const keys = ["a", "b", "c", "d"];
    expect([...extendedSelection(keys, "b", 3)!]).toEqual(["b", "c", "d"]);
    expect([...extendedSelection(keys, "c", 0)!]).toEqual(["a", "b", "c"]);
    expect(extendedSelection(keys, "zz", 1)).toBeNull();
  });

  it("toggledSelection adds or removes without mutating", () => {
    const base = new Set(["a"]);
    expect([...toggledSelection(base, "b")]).toEqual(["a", "b"]);
    expect([...toggledSelection(base, "a")]).toEqual([]);
    expect([...base]).toEqual(["a"]);
  });
});
