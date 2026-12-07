// The shared keyboard model for lists and tables whose rows take a click, a context menu and
// (sometimes) drag-to-reorder: grids (SongTable, RadioTable, AudioIssueTable), reorderable pinned
// items and saved stations. One mapping from key event to intent keeps the keys identical
// everywhere; each widget supplies the effect, because they virtualize and select differently.

export type RowKeyIntent =
  | { type: "move"; to: "prev" | "next" | "first" | "last" | "pageUp" | "pageDown" }
  /** Move and add the destination to the selection (Shift+Arrow). */
  | { type: "extend"; to: "prev" | "next" }
  /** Enter: play / open the row. */
  | { type: "activate" }
  /** Space: toggle the row in the selection. */
  | { type: "toggle" }
  /** Menu key or Shift+F10: open the row's context menu at the row. */
  | { type: "menu" }
  /** Alt+Arrow: the keyboard alternative to drag-to-reorder. */
  | { type: "reorder"; direction: -1 | 1 };

/** Which arrow keys move along a list: Up/Down for a column, Left/Right for a row, all four for a
 * wrapping card grid. */
type RowAxis = "vertical" | "horizontal" | "both";

export interface RowKeyOptions {
  axis?: RowAxis;
  /** Mirror Left/Right: in a right-to-left layout the previous item is to the right. */
  rtl?: boolean;
}

/** Decode a key event into a row intent, or null when the key isn't ours (the caller must not
 * `preventDefault` then). Ctrl/Meta chords are never ours: Ctrl+A etc. belong to the widget. */
export function rowKeyIntent(e: KeyboardEvent, opts: RowKeyOptions = {}): RowKeyIntent | null {
  const { axis = "vertical", rtl = false } = opts;
  if (e.ctrlKey || e.metaKey) return null;
  const prevKeys: string[] = [];
  const nextKeys: string[] = [];
  if (axis !== "horizontal") {
    prevKeys.push("ArrowUp");
    nextKeys.push("ArrowDown");
  }
  if (axis !== "vertical") {
    prevKeys.push(rtl ? "ArrowRight" : "ArrowLeft");
    nextKeys.push(rtl ? "ArrowLeft" : "ArrowRight");
  }
  const isPrev = prevKeys.includes(e.key);
  const isNext = nextKeys.includes(e.key);

  if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) return { type: "menu" };
  if (e.altKey) {
    if (isPrev) return { type: "reorder", direction: -1 };
    if (isNext) return { type: "reorder", direction: 1 };
    return null;
  }
  if (e.shiftKey) {
    if (isPrev) return { type: "extend", to: "prev" };
    if (isNext) return { type: "extend", to: "next" };
    return null;
  }
  if (isPrev) return { type: "move", to: "prev" };
  if (isNext) return { type: "move", to: "next" };
  switch (e.key) {
    case "Home":
      return { type: "move", to: "first" };
    case "End":
      return { type: "move", to: "last" };
    case "PageUp":
      return { type: "move", to: "pageUp" };
    case "PageDown":
      return { type: "move", to: "pageDown" };
    case "Enter":
      return { type: "activate" };
    case " ":
      return { type: "toggle" };
    default:
      return null;
  }
}

/** The index a `move` lands on, clamped to the list. `pageSize` is how many rows fit on screen. */
export function moveTarget(
  current: number,
  to: "prev" | "next" | "first" | "last" | "pageUp" | "pageDown",
  count: number,
  pageSize: number,
): number {
  if (count <= 0) return -1;
  const page = Math.max(1, pageSize - 1);
  const raw =
    to === "prev"
      ? current - 1
      : to === "next"
        ? current + 1
        : to === "first"
          ? 0
          : to === "last"
            ? count - 1
            : to === "pageUp"
              ? current - page
              : current + page;
  return Math.min(count - 1, Math.max(0, raw));
}

/** Where to open a context menu for a row reached from the keyboard: just under the row, a little
 * in from its start, the spot a right-click on the row's name would land. */
export function menuPointForElement(el: HTMLElement): { x: number; y: number } {
  const rect = el.getBoundingClientRect();
  return {
    x: Math.round(rect.left + Math.min(rect.width * 0.25, 160)),
    y: Math.round(rect.bottom),
  };
}

/** True when the key event came from a control inside the row (a rating star, a heart button)
 * rather than the row itself, so row shortcuts must leave it alone. */
export function isFromInnerControl(e: KeyboardEvent): boolean {
  return e.target !== e.currentTarget;
}

/** After a keyboard reorder moves a row's element, the browser drops its focus. Put it back on the
 * first control inside the row (or the row itself) once the DOM has settled. */
export function focusRowControl(row: HTMLElement | null | undefined): void {
  if (!row) return;
  const control = row.matches("button, a[href], [tabindex]")
    ? row
    : row.querySelector<HTMLElement>("button, a[href], [tabindex]:not([tabindex='-1'])");
  (control ?? row).focus();
}

/** Focus the element `find` returns, retrying for a few frames. A virtualized table draws a row
 * only after the scroll that brings it into view has been measured, which is a frame or two after
 * the keypress that asked for it. */
export async function focusRowWhenRendered(
  find: () => HTMLElement | null | undefined,
  frames = 6,
): Promise<boolean> {
  for (let i = 0; i < frames; i++) {
    const el = find();
    if (el) {
      focusRowControl(el);
      return true;
    }
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  }
  return false;
}

/** Scroll offset that brings the span `[top, bottom]` (scroller content coordinates) fully into
 * view, keeping `stickyTop` pixels clear under a sticky header. Returns `scrollTop` unchanged
 * when the span is already visible. */
export function scrollTopToReveal(
  scrollTop: number,
  viewHeight: number,
  top: number,
  bottom: number,
  stickyTop = 0,
): number {
  if (top < scrollTop + stickyTop) return Math.max(0, top - stickyTop);
  if (bottom > scrollTop + viewHeight) return bottom - viewHeight;
  return scrollTop;
}

/** Scrolls `scroller` just enough to show the span `[top, bottom]`, given in content coordinates
 * relative to `base` (the body's own offset in the scroller), clear of a sticky header. */
export function revealSpan(
  scroller: HTMLElement,
  base: number,
  top: number,
  bottom: number,
  stickyHeader?: HTMLElement,
): void {
  scroller.scrollTop = scrollTopToReveal(
    scroller.scrollTop,
    scroller.clientHeight,
    base + top,
    base + bottom,
    stickyHeader?.offsetHeight ?? 0,
  );
}

/** The selection after Shift+Arrow: every key from the anchor through `toIndex`, in list order.
 * Null when the anchor isn't in the list (nothing to extend from). */
export function extendedSelection(
  orderedKeys: readonly string[],
  anchorKey: string,
  toIndex: number,
): Set<string> | null {
  const anchor = orderedKeys.indexOf(anchorKey);
  if (anchor === -1) return null;
  const [lo, hi] = anchor <= toIndex ? [anchor, toIndex] : [toIndex, anchor];
  return new Set(orderedKeys.slice(lo, hi + 1));
}

/** A copy of `selected` with `key` added, or removed if it was there (Space). */
export function toggledSelection(selected: ReadonlySet<string>, key: string): Set<string> {
  const next = new Set(selected);
  if (!next.delete(key)) next.add(key);
  return next;
}
