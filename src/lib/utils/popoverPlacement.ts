import { VIEWPORT_EDGE_PADDING_PX } from "../constants";

/**
 * Which side of its anchor a popover opens on. `start` and `end` are inline
 * sides (left and right in LTR, swapped in RTL); `top` and `bottom` are physical.
 */
export type PopoverPlacement = "top" | "bottom" | "start" | "end";

/** Gap between the anchor and the popover. */
const POPOVER_GAP_PX = 8;
/** A popover is never squeezed below this height; it scrolls inside it instead. */
const MIN_HEIGHT_PX = 120;
/** Keeps the bloom origin off the popover's rounded corners. */
const ORIGIN_INSET_PX = 20;

export interface PopoverPlacementInput {
  /** The anchor's `getBoundingClientRect()`. */
  rect: { left: number; right: number; top: number; bottom: number };
  widthPx: number;
  placement: PopoverPlacement;
  rtl: boolean;
  viewport: {
    width: number;
    height: number;
    /** Lowest y a popover may extend to (above the PlayerBar dock). */
    bottomLimit: number;
  };
  /** Room the preferred side must have before the popover flips to the other. */
  minSpacePx: number;
}

export interface PopoverGeometry {
  /** The side it ended up on, after any flip. */
  placement: "top" | "bottom" | "left" | "right";
  left: number;
  /** Exactly one of `top` / `bottom` is set, so the height never needs measuring. */
  top?: number;
  bottom?: number;
  maxHeight: number;
  /** CSS `transform-origin`, pointing at the anchor. */
  origin: string;
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, hi));

/**
 * Where a popover goes, kept inside the window with the same edge padding and
 * dock clearance as ContextMenu. Needs only the popover's width: the height is
 * pinned by anchoring the edge nearest the anchor and capping `maxHeight`.
 */
export function computePopoverGeometry(input: PopoverPlacementInput): PopoverGeometry {
  const { rect, widthPx, rtl, viewport, minSpacePx } = input;
  const pad = VIEWPORT_EDGE_PADDING_PX;
  const gap = POPOVER_GAP_PX;
  const maxLeft = Math.max(pad, viewport.width - widthPx - pad);
  const placement =
    input.placement === "start" || input.placement === "end"
      ? (input.placement === "start") === rtl
        ? "right"
        : "left"
      : input.placement;

  if (placement === "top" || placement === "bottom") {
    const spaceTop = rect.top - gap - pad;
    const spaceBottom = viewport.bottomLimit - (rect.bottom + gap);
    const [space, opposite] =
      placement === "top" ? [spaceTop, spaceBottom] : [spaceBottom, spaceTop];
    const side =
      space < minSpacePx && opposite > space ? (placement === "top" ? "bottom" : "top") : placement;

    const left = clamp(rect.left + (rect.right - rect.left) / 2 - widthPx / 2, pad, maxLeft);
    const originX = clamp(
      Math.round((rect.left + rect.right) / 2 - left),
      ORIGIN_INSET_PX,
      widthPx - ORIGIN_INSET_PX,
    );
    if (side === "top") {
      return {
        placement: "top",
        left,
        bottom: viewport.height - rect.top + gap,
        maxHeight: Math.max(MIN_HEIGHT_PX, spaceTop),
        origin: `${originX}px bottom`,
      };
    }
    return {
      placement: "bottom",
      left,
      top: rect.bottom + gap,
      maxHeight: Math.max(MIN_HEIGHT_PX, spaceBottom),
      origin: `${originX}px top`,
    };
  }

  // Inline sides. "left"/"right" is the side of the anchor the popover opens on.
  const spaceLeft = rect.left - gap - pad;
  const spaceRight = viewport.width - rect.right - gap - pad;
  const [space, opposite] =
    placement === "left" ? [spaceLeft, spaceRight] : [spaceRight, spaceLeft];
  const fits = space >= widthPx || opposite <= space;
  const side = fits ? placement : placement === "left" ? "right" : "left";
  const rawLeft = side === "left" ? rect.left - gap - widthPx : rect.right + gap;
  const left = clamp(rawLeft, pad, maxLeft);
  const originX = side === "left" ? "right" : "left";

  // Hug whichever edge of the anchor leaves more room, so a sidebar footer
  // button opens upward and a header button opens downward.
  const centerY = (rect.top + rect.bottom) / 2;
  if (centerY > viewport.height / 2) {
    const bottom = Math.max(viewport.height - rect.bottom, viewport.height - viewport.bottomLimit);
    return {
      placement: side,
      left,
      bottom,
      maxHeight: Math.max(MIN_HEIGHT_PX, viewport.height - bottom - pad),
      origin: `${originX} bottom`,
    };
  }
  const top = clamp(rect.top, pad, Math.max(pad, viewport.bottomLimit - MIN_HEIGHT_PX));
  return {
    placement: side,
    left,
    top,
    maxHeight: Math.max(MIN_HEIGHT_PX, viewport.bottomLimit - top),
    origin: `${originX} top`,
  };
}
