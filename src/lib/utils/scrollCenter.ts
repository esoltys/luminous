/**
 * Scrolls `container` so `el` sits in the middle of its visible area, moving
 * nothing but `container` itself.
 *
 * Use this instead of `el.scrollIntoView({ block: "center" })` whenever the
 * scroll container is known. `scrollIntoView` scrolls every ancestor that can
 * scroll, including `overflow: hidden` boxes, so a centring request the
 * container alone can't satisfy (a line near the end of a list) scrolls an
 * ancestor instead; for the lyrics view that shifted the whole app shell up
 * and left it there (#2600).
 *
 * `el` must be a descendant of `container`. The position comes from bounding
 * rects, so it doesn't matter which ancestor is `el`'s offsetParent. The
 * browser clamps the result to the container's scroll range.
 */
export function centerInScroller(
  container: HTMLElement,
  el: Element,
  behavior: ScrollBehavior = "auto",
): void {
  const containerTop = container.getBoundingClientRect().top + container.clientTop;
  const rect = el.getBoundingClientRect();
  const top =
    container.scrollTop + (rect.top - containerTop) - (container.clientHeight - rect.height) / 2;
  container.scrollTo({ top, behavior });
}
