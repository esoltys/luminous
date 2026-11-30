import { describe, expect, it } from "vitest";
import { immersiveViewForShortcut } from "./globalShortcuts";

function keyEvent(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent("keydown", init);
}

describe("immersiveViewForShortcut", () => {
  it("maps Ctrl+2 and Cmd+2 to cover", () => {
    expect(immersiveViewForShortcut(keyEvent({ key: "2", ctrlKey: true }))).toBe("cover");
    expect(immersiveViewForShortcut(keyEvent({ key: "2", metaKey: true }))).toBe("cover");
  });

  it("maps Ctrl+4 and Cmd+4 to visualizer", () => {
    expect(immersiveViewForShortcut(keyEvent({ key: "4", ctrlKey: true }))).toBe("visualizer");
    expect(immersiveViewForShortcut(keyEvent({ key: "4", metaKey: true }))).toBe("visualizer");
  });

  it("allows Shift with Ctrl+digit for layouts like AZERTY", () => {
    expect(immersiveViewForShortcut(keyEvent({ key: "2", ctrlKey: true, shiftKey: true }))).toBe(
      "cover",
    );
    expect(immersiveViewForShortcut(keyEvent({ key: "4", ctrlKey: true, shiftKey: true }))).toBe(
      "visualizer",
    );
  });

  it("ignores AltGr (Ctrl+Alt) and unmodified or unrelated keys", () => {
    expect(
      immersiveViewForShortcut(keyEvent({ key: "2", ctrlKey: true, altKey: true })),
    ).toBeNull();
    expect(
      immersiveViewForShortcut(keyEvent({ key: "4", ctrlKey: true, altKey: true })),
    ).toBeNull();
    expect(immersiveViewForShortcut(keyEvent({ key: "2" }))).toBeNull();
    expect(immersiveViewForShortcut(keyEvent({ key: "4" }))).toBeNull();
    expect(immersiveViewForShortcut(keyEvent({ key: "1", ctrlKey: true }))).toBeNull();
    expect(immersiveViewForShortcut(keyEvent({ key: "3", ctrlKey: true }))).toBeNull();
  });
});
