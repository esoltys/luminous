/**
 * Reduced-motion-aware drop-ins for `svelte/transition`.
 *
 * Svelte transitions run in JavaScript, so the `@media (prefers-reduced-motion)`
 * rules in app.css/animations.css can't reach them. Import `fly`, `slide`,
 * `scale` and `fade` from here instead of `svelte/transition`: with the OS
 * "reduce motion" preference on, the transform-based ones degrade to an
 * opacity fade of the same duration ("fewer and gentler, never zero"), and
 * `slide` — which animates layout size rather than a transform, so a fade
 * would still make neighbours jump — collapses to an instant change.
 *
 * The preference is read each time a transition starts, so a change in OS
 * settings applies to the next transition without a reload.
 * `prefersReducedMotion()` is also reactive when read from a template or
 * effect, for motion that isn't a Svelte transition (e.g. a CSS class that
 * swaps a 3D flip for a cross-fade).
 *
 * `<html data-reduced-motion="reduce">` forces the same behaviour without the
 * OS setting, so Storybook's toolbar can show it (a page can't override a media
 * query). It can only add reduction, never cancel an OS "reduce" preference.
 * The app never sets it. animations.css honours it alongside its media
 * queries; component-scoped `@media (prefers-reduced-motion)` blocks do not.
 */
import {
  fade,
  fly as svelteFly,
  scale as svelteScale,
  slide as svelteSlide,
  type FlyParams,
  type ScaleParams,
  type SlideParams,
  type TransitionConfig,
} from "svelte/transition";
import { MediaQuery, createSubscriber } from "svelte/reactivity";

export { fade };

// Created on first read, not at import: MediaQuery calls matchMedia in its
// constructor, which test environments (jsdom) don't provide.
let reducedMotionQuery: MediaQuery | undefined;

/** Root attribute that forces reduced motion (see the module comment). */
export const REDUCED_MOTION_ATTRIBUTE = "data-reduced-motion";

// Makes reads of the root attribute reactive: an effect or template that read
// it re-runs when the attribute changes. Created lazily, like the media query.
let subscribeToRootAttribute: (() => void) | undefined;

function rootForcesReducedMotion(): boolean {
  if (typeof document === "undefined") return false;
  const root = document.documentElement;
  subscribeToRootAttribute ??= createSubscriber((update) => {
    const observer = new MutationObserver(update);
    observer.observe(root, { attributes: true, attributeFilter: [REDUCED_MOTION_ATTRIBUTE] });
    return () => observer.disconnect();
  });
  subscribeToRootAttribute();
  return root.getAttribute(REDUCED_MOTION_ATTRIBUTE) === "reduce";
}

export function prefersReducedMotion(): boolean {
  if (rootForcesReducedMotion()) return true;
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return false;
  reducedMotionQuery ??= new MediaQuery("(prefers-reduced-motion: reduce)");
  return reducedMotionQuery.current;
}

export function fly(node: Element, params: FlyParams = {}): TransitionConfig {
  if (!prefersReducedMotion()) return svelteFly(node, params);
  return fade(node, { delay: params.delay, duration: params.duration, easing: params.easing });
}

export function scale(node: Element, params: ScaleParams = {}): TransitionConfig {
  if (!prefersReducedMotion()) return svelteScale(node, params);
  return fade(node, { delay: params.delay, duration: params.duration, easing: params.easing });
}

export function slide(node: Element, params: SlideParams = {}): TransitionConfig {
  return svelteSlide(node, prefersReducedMotion() ? { ...params, duration: 0 } : params);
}

// Damped harmonic spring (stiffness 380, damping 26, mass 1) over a 450ms
// settling window, matching `--ease-spring` in animations.css.
const SPRING_SETTLE_S = 0.45;
const SPRING_STIFFNESS = 380;
const SPRING_DAMPING = 26;
const SPRING_W0 = Math.sqrt(SPRING_STIFFNESS);
const SPRING_ZETA = SPRING_DAMPING / (2 * SPRING_W0);
const SPRING_WD = SPRING_W0 * Math.sqrt(1 - SPRING_ZETA * SPRING_ZETA);
const SPRING_GAMMA = SPRING_ZETA * SPRING_W0;

/** Snappy spring easing (`spring(380, 26)`) for Svelte entrance transitions. */
export function springOut(t: number): number {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  const time = t * SPRING_SETTLE_S;
  return (
    1 -
    Math.exp(-SPRING_GAMMA * time) *
      (Math.cos(SPRING_WD * time) + (SPRING_GAMMA / SPRING_WD) * Math.sin(SPRING_WD * time))
  );
}
