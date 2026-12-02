/**
 * Shared RTL layout and horizontal-interaction helpers.
 *
 * CSS layout properties should prefer logical utilities (`start`, `end`, `ps`, `pe`,
 * `ms`, `me`, `border-s`, `border-e`, `text-start`, `text-end`). Use these helpers
 * where JS computes pixel coordinates, drag deltas, arrow-key directions, or SVG paths.
 */

/**
 * Whether `node`'s resolved CSS `direction` is right-to-left.
 * Reads computed style so DOM actions respect local `dir` overrides as well as `<html dir>`.
 */
export function isElementRtl(node: HTMLElement): boolean {
  return typeof getComputedStyle !== "undefined" && getComputedStyle(node).direction === "rtl";
}

/**
 * Signed width change (in px) for a horizontal drag or arrow step (`clientDeltaX`),
 * given whether the panel or column is anchored at its inline `start` or `end` edge.
 *
 * A `start`-anchored surface (left sidebar, table column, file browser column) grows when
 * dragged toward `end` (+X in LTR, -X in RTL); an `end`-anchored surface (info sidebar)
 * grows when dragged toward `start` (-X in LTR, +X in RTL).
 */
export function inlineResizeDelta(
  clientDeltaX: number,
  anchor: "start" | "end",
  rtl: boolean,
): number {
  const growsRight = anchor === "start" ? !rtl : rtl;
  return growsRight ? clientDeltaX : -clientDeltaX;
}

/**
 * Signed width step (in px) for a horizontal `ArrowLeft`/`ArrowRight` key press, or `0`
 * for any other key. Keeps keyboard resize handlers aligned with `inlineResizeDelta`.
 */
export function inlineArrowResizeStep(
  key: string,
  stepPx: number,
  anchor: "start" | "end",
  rtl: boolean,
): number {
  const arrowX = key === "ArrowRight" ? 1 : key === "ArrowLeft" ? -1 : 0;
  return arrowX === 0 ? 0 : inlineResizeDelta(arrowX * stepPx, anchor, rtl);
}
