<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { InfoIcon as Info } from "phosphor-svelte";
  import RightPanel from "./RightPanel.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import AreaPatternLayer from "./AreaPatternLayer.svelte";
  import { fly, slide } from "../utils/motion";
  import { i18n } from "../stores/i18n.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { inlineArrowResizeStep, inlineResizeDelta } from "../utils/rtl";
  import {
    RIGHT_PANEL_MIN_WIDTH_PX,
    RIGHT_PANEL_MAX_WIDTH_PX,
    PANEL_RESIZE_STEP_PX,
    PLAYER_DOCK_CLEARANCE_PX,
  } from "../constants";

  /**
   * Where the info sidebar lives. Pinned, it is docked beside the content. Unpinned, it
   * leaves the layout: a compact notch stays centered at the inline-end edge (right in LTR,
   * left in RTL, between the top bar and the player dock when `dockVisible`), and the sidebar
   * is an overlay that opens when the pointer rests on the notch and closes shortly after
   * the pointer leaves it, or on Escape or a click outside.
   *
   * The host paints the panel's surface in both places, so RightPanel itself is only content.
   *
   * Must sit inside a `relative` container that spans the area the overlay should cover.
   * `instant` snaps the slide, for keyboard-driven changes.
   */
  let { instant = false, dockVisible = false }: { instant?: boolean; dockVisible?: boolean } =
    $props();

  const PANEL_SLIDE_MS = 250;
  const OVERLAY_SLIDE_MS = 200;
  const OPEN_DELAY_MS = 120;
  const CLOSE_DELAY_MS = 250;

  // The notch echoes the pill-shaped view toggle that section headers put next to it: the same
  // height and end radius, running straight into the window edge. The info button starts
  // NOTCH_RADIUS - 12px in (`ps-[5px]`), which centres it on the arc.
  const NOTCH_WIDTH = 30;
  const NOTCH_HEIGHT = 34;
  const NOTCH_RADIUS = NOTCH_HEIGHT / 2;

  /** The notch outline, open along the window edge: at x = width in LTR, x = 0 in RTL. */
  function notchPath(rtl: boolean): string {
    const edge = rtl ? 0 : NOTCH_WIDTH;
    const arcX = rtl ? NOTCH_WIDTH - NOTCH_RADIUS : NOTCH_RADIUS;
    const sweep = rtl ? 1 : 0;
    return `M ${edge} 0 L ${arcX} 0 A ${NOTCH_RADIUS} ${NOTCH_RADIUS} 0 0 ${sweep} ${arcX} ${NOTCH_HEIGHT} L ${edge} ${NOTCH_HEIGHT}`;
  }

  let notchEdgePath = $derived(notchPath(i18n.isRtl));
  let notchSilhouettePath = $derived(`${notchEdgePath} Z`);

  let overlayEl = $state<HTMLElement | null>(null);
  let notchEl = $state<HTMLElement | null>(null);
  // Set when a close leaves the pointer resting on the notch, which would otherwise reopen the
  // overlay straight away; cleared once the pointer moves off the notch.
  let notchSuppressed = false;
  let resizing = false;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const layout = windowLayoutStore;
  let docked = $derived(layout.rightPanelPinned && !layout.isRightPanelAutoHidden);
  let showNotch = $derived(layout.hasRightNotch);
  let showOverlay = $derived(showNotch && layout.rightPanelPeeking);

  function later(fn: () => void, ms: number) {
    cancelTimer();
    timer = setTimeout(fn, ms);
  }

  function cancelTimer() {
    if (timer) clearTimeout(timer);
    timer = null;
  }

  function closeOverlay() {
    cancelTimer();
    layout.setRightPanelPeeking(false);
  }

  function onNotchEnter() {
    if (layout.rightPanelPeeking || notchSuppressed) return;
    later(() => layout.setRightPanelPeeking(true), OPEN_DELAY_MS);
  }

  function onOverlayLeave() {
    if (!resizing) later(closeOverlay, CLOSE_DELAY_MS);
  }

  // Unpinning leaves the sidebar up as an overlay: the pointer that clicked the pin icon is still
  // over the panel, and moving it away dismisses it.
  function togglePin() {
    layout.setRightPanelPinned(!layout.rightPanelPinned);
  }

  // However the overlay closed, no timer may outlive it.
  $effect(() => {
    if (!layout.rightPanelPeeking) cancelTimer();
  });

  $effect(() => {
    if (!showNotch) return;
    const onPointerMove = (e: PointerEvent) => {
      if (notchSuppressed && !notchEl?.contains(e.target as Node)) notchSuppressed = false;
    };
    window.addEventListener("pointermove", onPointerMove);
    return () => window.removeEventListener("pointermove", onPointerMove);
  });

  $effect(() => {
    if (!showOverlay) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        notchSuppressed = true;
        closeOverlay();
      }
    };
    const onPointerDown = (e: PointerEvent) => {
      if (overlayEl && !overlayEl.contains(e.target as Node)) closeOverlay();
    };
    const onBlur = () => closeOverlay();
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("blur", onBlur);
    };
  });

  // Pointer drag resizing (toward start increases): both modes anchor the panel to the inline-end edge.
  function startResize(e: PointerEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = layout.rightPanelWidth;
    const rtl = i18n.isRtl;
    resizing = true;

    function onPointerMove(moveEvent: PointerEvent) {
      const delta = inlineResizeDelta(moveEvent.clientX - startX, "end", rtl);
      layout.setRightPanelWidth(
        Math.max(RIGHT_PANEL_MIN_WIDTH_PX, Math.min(RIGHT_PANEL_MAX_WIDTH_PX, startWidth + delta)),
      );
    }

    function onPointerUp() {
      resizing = false;
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      // The pointer may have been released outside the overlay, which fires no leave event.
      if (overlayEl && !overlayEl.matches(":hover")) onOverlayLeave();
    }

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
  }

  function handleResizeKeyDown(e: KeyboardEvent) {
    const step = inlineArrowResizeStep(e.key, PANEL_RESIZE_STEP_PX, "end", i18n.isRtl);
    if (step === 0) return;
    e.preventDefault();
    e.stopPropagation();
    layout.setRightPanelWidth(
      Math.max(
        RIGHT_PANEL_MIN_WIDTH_PX,
        Math.min(RIGHT_PANEL_MAX_WIDTH_PX, layout.rightPanelWidth + step),
      ),
    );
  }
</script>

{#snippet resizeHandle()}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex — focusable separator with arrow-key resizing (ARIA separator pattern), which Svelte counts as non-interactive -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions — focusable separator with arrow-key resizing (ARIA separator pattern), which Svelte counts as non-interactive -->
  <div
    role="separator"
    aria-valuenow={layout.rightPanelWidth}
    aria-valuemin={RIGHT_PANEL_MIN_WIDTH_PX}
    aria-valuemax={RIGHT_PANEL_MAX_WIDTH_PX}
    aria-label={i18n.t("topNav.resizeRightPanel")}
    tabindex="0"
    class="relative w-1 bg-brand-border hover:bg-brand-accent/50 active:bg-brand-accent cursor-col-resize transition-colors self-stretch flex-shrink-0 z-30 touch-none focus:outline-none focus:bg-brand-accent"
    onpointerdown={startResize}
    onkeydown={handleResizeKeyDown}
  >
    <!-- Expanded hover/touch area wrapper -->
    <div class="absolute start-0 -end-2 top-0 bottom-0 cursor-col-resize"></div>
  </div>
{/snippet}

{#if docked}
  <div
    transition:slide={{ axis: "x", duration: instant ? 0 : PANEL_SLIDE_MS }}
    class="docked-surface relative h-full flex-shrink-0 flex overflow-hidden bg-brand-sidebar {themeStore.isGlassTheme
      ? 'glass-surface'
      : ''}"
  >
    <AreaPatternLayer area="rightSidebar" />
    {@render resizeHandle()}
    <RightPanel
      isOpen={true}
      width={layout.rightPanelWidth}
      pinned={true}
      onTogglePin={togglePin}
    />
  </div>
{/if}

{#if showNotch}
  <!-- A compact floating notch at the inline-end edge, vertically centered between the top bar and
       the player dock (when visible), so the content keeps full horizontal width and its
       scrollbar stays clear of the trigger. -->
  <div
    bind:this={notchEl}
    role="group"
    aria-label={i18n.t("topNav.rightPanelRail", {}, "Info sidebar")}
    style:top={dockVisible ? `calc(50% - ${PLAYER_DOCK_CLEARANCE_PX / 2}px)` : "50%"}
    style:width="{NOTCH_WIDTH}px"
    style:height="{NOTCH_HEIGHT}px"
    style:clip-path={`path('${notchSilhouettePath}')`}
    class="notch-surface absolute end-0 -translate-y-1/2 z-30 flex items-center justify-start ps-[5px] bg-brand-sidebar {themeStore.isGlassTheme
      ? 'glass-surface'
      : ''}"
    onpointerenter={onNotchEnter}
    onpointerleave={cancelTimer}
  >
    <!-- Stroke along the exact clip-path boundary: width 2 leaves a 1px inner border after clipping. -->
    <svg
      viewBox="0 0 {NOTCH_WIDTH} {NOTCH_HEIGHT}"
      class="pointer-events-none absolute inset-0 w-full h-full"
      aria-hidden="true"
    >
      <path d={notchEdgePath} fill="none" stroke="var(--color-border)" stroke-width="2" />
    </svg>
    <IconActionButton
      variant="ghost"
      size="sm"
      onclick={togglePin}
      title={i18n.t("topNav.pinRightPanel", {}, "Pin info sidebar")}
      class="relative"
    >
      <!-- Same glyph and size as the player bar's info button. -->
      {#snippet icon()}<Info class="w-5 h-5" />{/snippet}
    </IconActionButton>
  </div>
{/if}

{#if showOverlay}
  <div
    bind:this={overlayEl}
    transition:fly={{
      x: i18n.isRtl ? -layout.rightPanelWidth : layout.rightPanelWidth,
      duration: instant ? 0 : OVERLAY_SLIDE_MS,
      easing: cubicOut,
    }}
    role="presentation"
    class="absolute end-0 top-0 bottom-0 z-40 flex shadow-2xl float-surface"
    onpointerenter={cancelTimer}
    onpointerleave={onOverlayLeave}
  >
    <AreaPatternLayer area="rightSidebar" />
    {@render resizeHandle()}
    <RightPanel
      isOpen={true}
      width={layout.rightPanelWidth}
      pinned={false}
      onTogglePin={togglePin}
    />
  </div>
{/if}

<style>
  /* Keep the notch out of flex flow even when .glass-surface (which sets
     `position: relative` in app.css) is applied, and match the pinned
     sidebar's solid-glass background so bg-main doesn't bleed through. */
  .notch-surface {
    position: absolute;
  }

  .notch-surface.glass-surface,
  .docked-surface.glass-surface {
    -webkit-backdrop-filter: none !important;
    backdrop-filter: none !important;
    background-color: var(--glass-solid-sidebar) !important;
  }

  /* Docked, nothing renders behind the panel but the flat bg-main canvas, so
     it paints the glass result as a solid color instead of running a
     backdrop-filter (see flatGlassColor() in theme.svelte.ts). Only the inset
     highlight of --glass-shadow: as before, when the panel inside this
     overflow-hidden wrapper carried it, the elevation stays off the content. */
  .docked-surface.glass-surface {
    border-color: var(--glass-border-color, var(--color-border)) !important;
    box-shadow: var(--glass-highlight, none);
  }
</style>
