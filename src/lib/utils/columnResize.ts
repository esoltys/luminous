import type { Attachment } from "svelte/attachments";
import type { VisibleColumns } from "../stores/collection.svelte";
import type { RatingStyle } from "../stores/prefs.svelte";
import { inlineResizeDelta, isElementRtl } from "./rtl";

/** Minimum column width in pixels — users can intentionally squeeze columns very small. */
const MIN_WIDTH_PX = 40;

/** Default rating-column width per style, sized to `SongRating`'s 24px hit targets. */
export const RATING_COLUMN_WIDTH: Record<RatingStyle, string> = {
  heart: "56px",
  stars: "152px",
  both: "184px",
};

/** Singleton style injection so the CSS is added only once per page load. */
let styleInjected = false;
function ensureStyles() {
  if (styleInjected || typeof document === "undefined") return;
  styleInjected = true;
  const style = document.createElement("style");
  style.textContent = `
    .col-resize-handle {
      position: absolute;
      top: 0;
      inset-inline-end: -3px;
      width: 6px;
      height: 100%;
      cursor: col-resize;
      z-index: 20;
      border-inline-end: 2px solid transparent;
      transition: border-color 120ms ease;
    }
    .col-resize-handle:hover,
    .col-resize-handle.col-resize-dragging {
      border-inline-end-color: var(--color-brand-accent, #6366f1);
    }

    /* Full-height vertical drag marker — appended to <body> during a drag */
    .col-resize-marker {
      position: fixed;
      top: 0;
      bottom: 0;
      width: 2px;
      pointer-events: none;
      z-index: 9999;
      background: var(--color-brand-accent, #6366f1);
      box-shadow: 0 0 6px 1px color-mix(in srgb, var(--color-brand-accent, #6366f1) 60%, transparent);
      opacity: 0;
      transition: opacity 80ms ease;
    }
    .col-resize-marker.col-resize-marker-visible {
      opacity: 1;
    }
  `;
  document.head.appendChild(style);
}

/** Singleton drag marker shared across all column resize instances. */
let marker: HTMLDivElement | null = null;

function getMarker(): HTMLDivElement {
  if (!marker) {
    marker = document.createElement("div");
    marker.className = "col-resize-marker";
    marker.setAttribute("aria-hidden", "true");
    document.body.appendChild(marker);
  }
  return marker;
}

function showMarker(x: number) {
  const m = getMarker();
  m.style.left = `${x}px`;
  // Trigger the CSS transition by setting the class on the next frame
  requestAnimationFrame(() => m.classList.add("col-resize-marker-visible"));
}

function moveMarker(x: number) {
  if (marker) marker.style.left = `${x}px`;
}

function hideMarker() {
  marker?.classList.remove("col-resize-marker-visible");
}

export interface ColumnResizeOptions<K extends string = keyof VisibleColumns> {
  /** The column key — passed back to `onResize` and `onReset`. */
  column: K;
  /** Narrowest this column can be dragged, when it needs more than the usual minimum. */
  minWidthPx?: number;
  /**
   * Called when the user finishes dragging with the new pixel width.
   * Note: if the column was previously `fr`-based, the caller must read the
   * *rendered* width at drag start (passed as the initial width) and switch
   * to a `px` value from that point on.
   */
  onResize: (column: K, widthPx: number) => void;
  /** Called when the user double-clicks the handle to reset the column to its default width. */
  onReset?: (column: K) => void;
}

/**
 * Svelte action that attaches a drag handle to the inline-end edge of a header cell.
 *
 * Usage:
 * ```svelte
 * <div {@attach columnResize(() => ({ column: "title", onResize: handleResize, onReset: handleReset }))}
 *      style="position: relative;">
 *   Title
 * </div>
 * ```
 *
 * The header cell must have `position: relative` (or any non-static positioning)
 * for the absolutely-positioned handle overlay to work correctly.
 *
 * Accepts a getter so fresh option objects created during parent re-renders do not
 * tear down and re-create the handle element mid-drag.
 */
export function columnResize<K extends string = keyof VisibleColumns>(
  getOpts: () => ColumnResizeOptions<K>,
): Attachment<HTMLElement> {
  return (node) => {
    ensureStyles();

    // Inject the drag handle div
    const handle = document.createElement("div");
    handle.className = "col-resize-handle";
    handle.setAttribute("aria-hidden", "true");
    node.appendChild(handle);

    // --- Drag state ---
    let dragging = false;
    let startX = 0;
    let startWidth = 0;
    let rtl = false;

    function markerXForWidth(width: number): number {
      // Place the marker at the inline-end edge of the column as it would be after resize.
      const rect = node.getBoundingClientRect();
      return rtl ? rect.right - width - 1 : rect.left + width - 1; // -1 so the 2px line is centred on the border
    }

    function onPointerDown(e: PointerEvent) {
      // Only respond to primary button
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();

      dragging = true;
      startX = e.clientX;
      rtl = isElementRtl(node);
      // Measure the current rendered width of the header cell (works for both px and fr columns)
      startWidth = node.getBoundingClientRect().width;

      handle.classList.add("col-resize-dragging");
      handle.setPointerCapture(e.pointerId);

      showMarker(markerXForWidth(startWidth));
    }

    function onPointerMove(e: PointerEvent) {
      if (!dragging) return;
      const delta = inlineResizeDelta(e.clientX - startX, "start", rtl);
      const newWidth = Math.max(getOpts().minWidthPx ?? MIN_WIDTH_PX, startWidth + delta);
      // Live-update the node width so the user sees feedback immediately;
      // the actual grid column value is updated only on pointerup to avoid
      // triggering excessive store writes and re-renders.
      node.style.width = `${newWidth}px`;
      moveMarker(markerXForWidth(newWidth));
    }

    function onPointerUp(e: PointerEvent) {
      if (!dragging) return;
      dragging = false;
      handle.classList.remove("col-resize-dragging");
      hideMarker();

      const delta = inlineResizeDelta(e.clientX - startX, "start", rtl);
      const finalWidth = Math.max(getOpts().minWidthPx ?? MIN_WIDTH_PX, startWidth + delta);
      // Clear the inline width — the grid will now take over with the stored px value
      node.style.width = "";

      const opts = getOpts();
      opts.onResize(opts.column, Math.round(finalWidth));
    }

    function onDoubleClick(e: MouseEvent) {
      e.preventDefault();
      e.stopPropagation();
      const opts = getOpts();
      opts.onReset?.(opts.column);
    }

    handle.addEventListener("pointerdown", onPointerDown);
    handle.addEventListener("pointermove", onPointerMove);
    handle.addEventListener("pointerup", onPointerUp);
    handle.addEventListener("dblclick", onDoubleClick);

    return () => {
      handle.removeEventListener("pointerdown", onPointerDown);
      handle.removeEventListener("pointermove", onPointerMove);
      handle.removeEventListener("pointerup", onPointerUp);
      handle.removeEventListener("dblclick", onDoubleClick);
      handle.remove();
    };
  };
}
