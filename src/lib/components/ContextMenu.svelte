<!--
  @component
  The right-click menu every list, card and row builds on. It opens at `x`, `y`, stays inside the window (scrolling when taller than it), and calls `onClose` on Escape or a click outside. Fill it with ContextMenuItem, ContextMenuDivider and ContextMenuSubmenu rows.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import type { Snippet } from "svelte";
  import { viewportBottomLimitPx } from "../utils/viewport";
  import { portal } from "../utils/portal";
  import { handleMenuNavigationKey } from "../utils/menuKeyboard";
  import {
    CONTEXT_MENU_WIDTH_PX,
    CONTEXT_MENU_LAYER_ATTR,
    VIEWPORT_EDGE_PADDING_PX,
  } from "../constants";

  interface Props {
    x: number;
    y: number;
    onClose: () => void;
    children: Snippet;
    /** Menu width in px, for rows that carry more than an icon and a label. Default: w-52. */
    widthPx?: number;
    /** Stacking layer, for a menu opened from a surface above the default `z-50` (e.g. a toast). */
    zClass?: string;
  }

  let { x, y, onClose, children, widthPx, zClass = "z-50" }: Props = $props();

  let menuEl = $state<HTMLDivElement | null>(null);
  // Real rendered height measured on mount, so callers never supply a height.
  let measuredHeight = $state(0);

  // Keep menu inside viewport boundaries
  let adjustedX = $derived.by(() => {
    if (typeof window === "undefined") return x;
    return Math.max(
      VIEWPORT_EDGE_PADDING_PX,
      Math.min(
        x,
        window.innerWidth - (widthPx ?? CONTEXT_MENU_WIDTH_PX) - VIEWPORT_EDGE_PADDING_PX,
      ),
    );
  });

  // Tallest the menu may be: a menu taller than this scrolls instead of
  // running off the bottom of a short window. Flyouts can't be children of
  // this scroll container; see ContextMenuSubmenu.
  let maxHeight = $derived(
    typeof window === "undefined"
      ? undefined
      : Math.max(0, viewportBottomLimitPx() - VIEWPORT_EDGE_PADDING_PX),
  );

  let adjustedY = $derived.by(() => {
    if (typeof window === "undefined") return y;
    const maxY = viewportBottomLimitPx() - measuredHeight;
    // Never push the top edge off-screen when the menu is taller than the window.
    return Math.max(VIEWPORT_EDGE_PADDING_PX, Math.min(y, maxY));
  });

  let previousFocus: HTMLElement | null = null;

  function closeFromKeyboard() {
    onClose();
    if (previousFocus && previousFocus.isConnected) {
      previousFocus.focus({ preventScroll: true });
    }
  }

  function handleWindowClick(e: MouseEvent) {
    const target = e.target as Element;
    if (menuEl && !menuEl.contains(target) && !target.closest?.(`[${CONTEXT_MENU_LAYER_ATTR}]`)) {
      onClose();
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.target as Element | null)?.closest?.(`[${CONTEXT_MENU_LAYER_ATTR}]`)) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeFromKeyboard();
      return;
    }
    handleMenuNavigationKey(e, menuEl);
  }

  onMount(() => {
    previousFocus = document.activeElement as HTMLElement | null;
    // Move focus off the opener (card/row) into the menu container so ArrowDown lands on item 0
    // and ArrowUp lands on the last item, without showing a focus highlight on mouse right-click.
    menuEl?.focus({ preventScroll: true });
    window.addEventListener("mousedown", handleWindowClick);
    window.addEventListener("keydown", handleKeydown);
    return () => {
      window.removeEventListener("mousedown", handleWindowClick);
      window.removeEventListener("keydown", handleKeydown);
    };
  });
</script>

<div
  {@attach portal}
  bind:this={menuEl}
  bind:offsetHeight={measuredHeight}
  style:width={widthPx === undefined ? undefined : `${widthPx}px`}
  style="left: {adjustedX}px; top: {adjustedY}px;{maxHeight === undefined
    ? ''
    : ` max-height: ${maxHeight}px;`}"
  class="fixed {zClass} {widthPx === undefined
    ? 'w-52'
    : ''} overflow-y-auto float-surface border border-brand-border/80 rounded-xl shadow-2xl py-1.5 text-xs text-brand-text-primary select-none focus:outline-none"
  role="menu"
  tabindex="-1"
>
  {@render children()}
</div>
