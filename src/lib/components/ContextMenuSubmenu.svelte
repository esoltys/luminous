<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import type { Component, Snippet } from "svelte";
  import { CaretRightIcon as CaretRight } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { viewportBottomLimitPx } from "../utils/viewport";
  import { portal } from "../utils/portal";
  import {
    focusMenuItem,
    getEnabledMenuItems,
    handleMenuNavigationKey,
  } from "../utils/menuKeyboard";
  import {
    CONTEXT_SUBMENU_WIDTH_PX,
    VIEWPORT_EDGE_PADDING_PX,
    CONTEXT_MENU_LAYER_ATTR,
  } from "../constants";

  interface Props {
    icon: Component<{ class?: string }>;
    label: string;
    /** Flyout width in px. */
    width?: number;
    /** Flyout content; receives `close` for item handlers that dismiss the flyout. */
    children: Snippet<[() => void]>;
  }

  let { icon: Icon, label, width = CONTEXT_SUBMENU_WIDTH_PX, children }: Props = $props();

  // A flyout cannot live inside its parent menu, which scrolls (overflow clips
  // absolute children), so it is portaled to <body> and placed from the
  // trigger's rect, clamped to the viewport above the player dock; it scrolls
  // itself when too tall.
  let isOpen = $state(false);
  let closeTimer: ReturnType<typeof setTimeout> | null = null;
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let flyoutEl = $state<HTMLDivElement | null>(null);
  let triggerRect = $state<DOMRect | null>(null);
  let flyoutHeight = $state(0);

  const bottomLimit = $derived(typeof window === "undefined" ? 0 : viewportBottomLimitPx());
  const maxHeight = $derived(Math.max(0, bottomLimit - VIEWPORT_EDGE_PADDING_PX));
  const left = $derived.by(() => {
    if (!triggerRect || typeof window === "undefined") return 0;
    const fitsRight = triggerRect.right + width + VIEWPORT_EDGE_PADDING_PX <= window.innerWidth;
    const fitsLeft = triggerRect.left - width - VIEWPORT_EDGE_PADDING_PX >= 0;
    const opensLeft = i18n.isRtl ? fitsLeft || !fitsRight : !fitsRight && fitsLeft;
    // Overlap the trigger by 2px so the pointer never crosses a gap that
    // would fire mouseleave before it reaches the flyout.
    const x = opensLeft ? triggerRect.left + 2 - width : triggerRect.right - 2;
    return Math.max(
      VIEWPORT_EDGE_PADDING_PX,
      Math.min(x, window.innerWidth - width - VIEWPORT_EDGE_PADDING_PX),
    );
  });
  const top = $derived(
    triggerRect
      ? Math.max(VIEWPORT_EDGE_PADDING_PX, Math.min(triggerRect.top, bottomLimit - flyoutHeight))
      : 0,
  );

  function cancelClose() {
    if (closeTimer) clearTimeout(closeTimer);
    closeTimer = null;
  }

  function open() {
    cancelClose();
    if (!isOpen && triggerEl) triggerRect = triggerEl.getBoundingClientRect();
    isOpen = true;
  }

  function scheduleClose() {
    cancelClose();
    closeTimer = setTimeout(() => (isOpen = false), 150);
  }

  function close() {
    cancelClose();
    isOpen = false;
  }

  async function openFromKeyboard() {
    open();
    await tick();
    if (!flyoutEl) return;
    const items = getEnabledMenuItems(flyoutEl);
    if (items.length > 0) {
      focusMenuItem(items[0]);
    } else {
      flyoutEl.focus({ preventScroll: true });
    }
  }

  // Scrolling the parent menu moves the trigger out from under the flyout.
  function handleScroll(e: Event) {
    if (isOpen && !(e.target as Element | null)?.closest?.(`[${CONTEXT_MENU_LAYER_ATTR}]`)) {
      close();
    }
  }

  onDestroy(cancelClose);
</script>

<svelte:window onscrollcapture={handleScroll} />

<button
  bind:this={triggerEl}
  type="button"
  class="w-full text-start px-3 py-1.5 flex items-center gap-2.5 transition-colors focus:outline-none hover:bg-brand-main hover:text-brand-text-primary focus:bg-brand-main focus:text-brand-text-primary {isOpen
    ? 'bg-brand-main text-brand-text-primary'
    : 'text-brand-text-primary'}"
  role="menuitem"
  aria-haspopup="menu"
  aria-expanded={isOpen}
  onmouseenter={open}
  onmouseleave={scheduleClose}
  onclick={() => (isOpen ? close() : open())}
  onkeydown={(e) => {
    const openKey = i18n.isRtl ? "ArrowLeft" : "ArrowRight";
    if (e.key === openKey || e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      void openFromKeyboard();
    }
  }}
>
  <Icon class="w-3.5 h-3.5 shrink-0 text-brand-text-secondary" />
  <span class="flex-1">{label}</span>
  <CaretRight
    class="w-3 h-3 shrink-0 text-brand-text-secondary rtl:rotate-180 {isOpen
      ? 'text-brand-text-primary'
      : ''}"
  />
</button>

{#if isOpen}
  <div
    use:portal
    bind:this={flyoutEl}
    {...{ [CONTEXT_MENU_LAYER_ATTR]: "" }}
    bind:offsetHeight={flyoutHeight}
    style="left: {left}px; top: {top}px; width: {width}px; max-height: {maxHeight}px;"
    class="fixed z-50 overflow-y-auto float-surface border border-brand-border/80 rounded-xl shadow-2xl py-1.5 text-xs text-brand-text-primary select-none focus:outline-none"
    role="menu"
    tabindex="-1"
    onmouseenter={open}
    onmouseleave={scheduleClose}
    onkeydown={(e) => {
      const closeKey = i18n.isRtl ? "ArrowRight" : "ArrowLeft";
      if (e.key === closeKey || e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        close();
        triggerEl?.focus({ preventScroll: true });
        return;
      }
      handleMenuNavigationKey(e, flyoutEl);
    }}
  >
    {@render children(close)}
  </div>
{/if}
