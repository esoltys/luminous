<!--
  @component
  A small non-modal panel anchored to the control that opened it: a settings drawer, a status detail, a quick form. It opens beside `anchor`, stays inside the window (flipping sides when the preferred one is too tight, and scrolling when taller than the room), and calls `onClose` on Escape or a mousedown outside it. The page stays usable behind it, so it is `role="dialog"` without `aria-modal` and traps no focus. Focus moves into it on open and returns to the anchor on close. Mount it only while open (`{#if open}`). Use `Modal` for a centred, blocking dialog and `ContextMenu` for a menu.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import type { Snippet } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { portal } from "../utils/portal";
  import { prefersReducedMotion, springOut } from "../utils/motion";
  import { viewportBottomLimitPx } from "../utils/viewport";
  import {
    computePopoverGeometry,
    type PopoverGeometry,
    type PopoverPlacement,
  } from "../utils/popoverPlacement";
  import { i18n } from "../stores/i18n.svelte";

  interface Props {
    /** The control the popover is anchored to; clicks on it don't count as outside clicks. */
    anchor: HTMLElement;
    /** Preferred side of the anchor. Default: `bottom`. */
    placement?: PopoverPlacement;
    /** Accessible name of the dialog. */
    title: string;
    onClose: () => void;
    children: Snippet;
    /** Width in px. Default: 340. */
    widthPx?: number;
    /** Free room the preferred side needs before the popover flips to the other. Default: 240. */
    minSpacePx?: number;
    /** Stacking layer, for a popover opened over a surface above the default `z-50`. */
    zClass?: string;
  }

  let {
    anchor,
    placement = "bottom",
    title,
    onClose,
    children,
    widthPx = 340,
    minSpacePx = 240,
    zClass = "z-50",
  }: Props = $props();

  let popoverEl = $state<HTMLDivElement | null>(null);
  // Bumped when the window resizes or anything scrolls, so the anchor is re-measured.
  let remeasure = $state(0);

  // The parent can clear its anchor binding while this is still unmounting, so
  // once the anchor is gone the last placement stands.
  let lastGeometry: PopoverGeometry;
  let geometry = $derived.by(() => {
    void remeasure;
    if (anchor) {
      lastGeometry = computePopoverGeometry({
        rect: anchor.getBoundingClientRect(),
        widthPx,
        placement,
        rtl: i18n.isRtl,
        viewport: {
          width: window.innerWidth,
          height: window.innerHeight,
          bottomLimit: viewportBottomLimitPx(),
        },
        minSpacePx,
      });
    }
    return lastGeometry;
  });

  let style = $derived(
    `left: ${geometry.left}px; width: ${widthPx}px; max-height: ${geometry.maxHeight}px; ` +
      `transform-origin: ${geometry.origin}; ` +
      (geometry.bottom === undefined ? `top: ${geometry.top}px;` : `bottom: ${geometry.bottom}px;`),
  );

  // Hand-rolled rather than motion.ts's scale/fly because the bloom grows
  // from the anchor; under reduced motion it drops to a plain fade.
  function bloom(t: number, above: boolean) {
    if (prefersReducedMotion()) return `opacity: ${t};`;
    const y = (above ? 8 : -8) * (1 - t);
    const opacity = Math.min(1, Math.max(0, t));
    return `transform: scale(${0.9 + 0.1 * t}) translateY(${y}px); opacity: ${opacity};`;
  }

  // `global`: the parent unmounts this component, not an enclosing block here.
  function bloomIn(_node: HTMLElement) {
    const above = geometry.placement === "top";
    return { duration: 180, easing: springOut, css: (t: number) => bloom(t, above) };
  }

  function bloomOut(_node: HTMLElement) {
    const above = geometry.placement === "top";
    return { duration: 150, easing: cubicOut, css: (t: number) => bloom(t, above) };
  }

  onMount(() => {
    // Held here: the parent can clear its anchor binding before this teardown runs.
    const opener = anchor;
    const onMouseDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (popoverEl && !popoverEl.contains(target) && !opener.contains(target)) onClose();
    };
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    const onMove = () => remeasure++;
    // Mounted after the opening click's mousedown, so that click can't read as outside.
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeydown);
    window.addEventListener("resize", onMove);
    window.addEventListener("scroll", onMove, true);

    if (popoverEl && !popoverEl.contains(document.activeElement))
      popoverEl.focus({ preventScroll: true });

    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeydown);
      window.removeEventListener("resize", onMove);
      window.removeEventListener("scroll", onMove, true);
      // Hand focus back unless the user has already moved it to something else.
      const active = document.activeElement;
      if (!active || active === document.body || popoverEl?.contains(active)) {
        if (opener.isConnected) opener.focus({ preventScroll: true });
      }
    };
  });
</script>

<!-- A non-modal dialog: the page stays usable and focus isn't trapped, so no aria-modal. -->
<div
  {@attach portal}
  bind:this={popoverEl}
  {style}
  in:bloomIn|global
  out:bloomOut|global
  class="fixed {zClass} float-surface border border-brand-border/60 rounded-xl shadow-2xl overflow-y-auto custom-scrollbar text-brand-text-primary outline-none"
  role="dialog"
  aria-label={title}
  tabindex="-1"
>
  {@render children()}
</div>
