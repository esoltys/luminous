import type { LabelledCoverTarget } from "../types/coverTarget";

/**
 * Cards that accept a dropped image as their cover art (#2748).
 *
 * OS file drops arrive at the webview level with a window position, not at a DOM element, so
 * cards register themselves here and the opener store asks which one is under the pointer.
 */
const registry = new WeakMap<Element, LabelledCoverTarget>();

const HOST_ATTRIBUTE = "data-cover-drop";
/** Painted on the card the drag is over. Inset so it is not clipped by the grid cell. */
const HIGHLIGHT_CLASSES = ["ring-2", "ring-inset", "ring-brand-accent"];

/** Svelte action: `use:coverDropTarget={{ target, label }}` makes the element a drop target. */
export function coverDropTarget(node: HTMLElement, params: LabelledCoverTarget | null | undefined) {
  function apply(next: LabelledCoverTarget | null | undefined) {
    if (next) {
      registry.set(node, next);
      node.setAttribute(HOST_ATTRIBUTE, "");
    } else {
      registry.delete(node);
      node.removeAttribute(HOST_ATTRIBUTE);
    }
  }
  apply(params);
  return {
    update: apply,
    destroy() {
      registry.delete(node);
      node.classList.remove(...HIGHLIGHT_CLASSES);
    },
  };
}

export interface CoverDropHit {
  element: HTMLElement;
  drop: LabelledCoverTarget;
}

/** The registered card under a viewport point (CSS pixels), or null. */
export function coverDropTargetAt(x: number, y: number): CoverDropHit | null {
  const host = document.elementFromPoint(x, y)?.closest<HTMLElement>(`[${HOST_ATTRIBUTE}]`);
  const drop = host ? registry.get(host) : undefined;
  return host && drop ? { element: host, drop } : null;
}

let highlighted: HTMLElement | null = null;

/** Highlights `element` as the current drop target and clears the previous one. */
export function highlightCoverDropTarget(element: HTMLElement | null) {
  if (highlighted === element) return;
  highlighted?.classList.remove(...HIGHLIGHT_CLASSES);
  element?.classList.add(...HIGHLIGHT_CLASSES);
  highlighted = element;
}
