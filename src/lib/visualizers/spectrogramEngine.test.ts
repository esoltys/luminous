import { describe, expect, it } from "vitest";
import { SpectrogramEngine } from "./spectrogramEngine";

describe("SpectrogramEngine", () => {
  it("starts silent", () => {
    const engine = new SpectrogramEngine(3, 2);
    expect(engine.count).toBe(0);
    expect(engine.level(0, 0)).toBe(0);
  });

  it("stores a column as bytes, lowest row first", () => {
    const engine = new SpectrogramEngine(3, 2);
    engine.push([1, 0.5]);
    expect(engine.count).toBe(1);
    expect([engine.level(0, 0), engine.level(0, 1)]).toEqual([255, 128]);
  });

  it("overwrites the oldest column once full", () => {
    const engine = new SpectrogramEngine(2, 1);
    for (const level of [0.2, 0.4, 0.6]) engine.push([level]);
    expect(engine.count).toBe(3);
    expect(engine.level(2, 0)).toBe(153);
    expect(engine.level(1, 0)).toBe(102);
    // Column 0's slot now holds column 2.
    expect(engine.level(0, 0)).toBe(153);
  });

  it("keeps the loudest level when merging rows, so a thin tone survives", () => {
    const engine = new SpectrogramEngine(1, 2);
    engine.push([0, 0, 1, 0, 0, 0, 0, 0.2]);
    expect([engine.level(0, 0), engine.level(0, 1)]).toEqual([255, 51]);
  });

  it("fills every row from a shorter frame", () => {
    const engine = new SpectrogramEngine(1, 4);
    engine.push([1, 0]);
    expect([0, 1, 2, 3].map((row) => engine.level(0, row))).toEqual([255, 255, 0, 0]);
  });

  it("ignores an empty frame", () => {
    const engine = new SpectrogramEngine(2, 1);
    engine.push([]);
    expect(engine.count).toBe(0);
  });
});
