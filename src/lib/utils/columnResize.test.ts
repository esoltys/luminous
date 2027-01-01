import { describe, it, expect, vi, afterEach } from "vitest";
import { columnResize } from "./columnResize";

describe("columnResize attachment", () => {
  afterEach(() => {
    document.body.innerHTML = "";
    vi.restoreAllMocks();
  });

  it("expands width when dragging right in LTR and when dragging left in RTL", () => {
    const onResize = vi.fn();

    const ltrCell = document.createElement("div");
    ltrCell.style.direction = "ltr";
    vi.spyOn(ltrCell, "getBoundingClientRect").mockReturnValue({
      left: 100,
      right: 250,
      width: 150,
      top: 0,
      bottom: 32,
      height: 32,
      x: 100,
      y: 0,
      toJSON: () => ({}),
    });
    document.body.appendChild(ltrCell);

    const ltrCleanup = columnResize(() => ({ column: "title", onResize }))(ltrCell);
    const ltrHandle = ltrCell.querySelector<HTMLElement>(".col-resize-handle")!;
    ltrHandle.setPointerCapture = vi.fn();

    ltrHandle.dispatchEvent(
      new PointerEvent("pointerdown", { button: 0, clientX: 250, pointerId: 1 }),
    );
    ltrHandle.dispatchEvent(new PointerEvent("pointermove", { clientX: 280, pointerId: 1 }));
    expect(ltrCell.style.width).toBe("180px");
    ltrHandle.dispatchEvent(new PointerEvent("pointerup", { clientX: 280, pointerId: 1 }));
    expect(onResize).toHaveBeenLastCalledWith("title", 180);
    ltrCleanup?.();

    const rtlCell = document.createElement("div");
    rtlCell.style.direction = "rtl";
    vi.spyOn(rtlCell, "getBoundingClientRect").mockReturnValue({
      left: 100,
      right: 250,
      width: 150,
      top: 0,
      bottom: 32,
      height: 32,
      x: 100,
      y: 0,
      toJSON: () => ({}),
    });
    document.body.appendChild(rtlCell);

    const rtlCleanup = columnResize(() => ({ column: "artist", onResize }))(rtlCell);
    const rtlHandle = rtlCell.querySelector<HTMLElement>(".col-resize-handle")!;
    rtlHandle.setPointerCapture = vi.fn();

    // Dragging left (-30px) in RTL increases the column width.
    rtlHandle.dispatchEvent(
      new PointerEvent("pointerdown", { button: 0, clientX: 100, pointerId: 2 }),
    );
    rtlHandle.dispatchEvent(new PointerEvent("pointermove", { clientX: 70, pointerId: 2 }));
    expect(rtlCell.style.width).toBe("180px");
    rtlHandle.dispatchEvent(new PointerEvent("pointerup", { clientX: 70, pointerId: 2 }));
    expect(onResize).toHaveBeenLastCalledWith("artist", 180);
    rtlCleanup?.();
  });

  it("stops at a column's own minimum width, in the preview and in what it saves", () => {
    const onResize = vi.fn();
    const cell = document.createElement("div");
    document.body.appendChild(cell);
    vi.spyOn(cell, "getBoundingClientRect").mockReturnValue({ left: 0, width: 150 } as DOMRect);

    const cleanup = columnResize(() => ({ column: "title", minWidthPx: 120, onResize }))(cell);
    const handle = cell.querySelector<HTMLElement>(".col-resize-handle")!;
    handle.setPointerCapture = vi.fn();

    handle.dispatchEvent(new PointerEvent("pointerdown", { button: 0, clientX: 150 }));
    handle.dispatchEvent(new PointerEvent("pointermove", { clientX: 0 }));
    expect(cell.style.width).toBe("120px");
    handle.dispatchEvent(new PointerEvent("pointerup", { clientX: 0 }));
    expect(onResize).toHaveBeenLastCalledWith("title", 120);
    cleanup?.();
  });
});
