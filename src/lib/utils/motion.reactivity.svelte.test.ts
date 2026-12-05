import { describe, it, expect, vi, afterEach } from "vitest";
import { flushSync } from "svelte";
// Imported statically, unlike motion.test.ts: that file resets modules per
// test, which gives motion.ts its own copy of Svelte's runtime, and an effect
// created here would never see the subscriptions made there.
import { prefersReducedMotion, REDUCED_MOTION_ATTRIBUTE } from "./motion";

describe("prefersReducedMotion reactivity", () => {
  afterEach(() => {
    document.documentElement.removeAttribute(REDUCED_MOTION_ATTRIBUTE);
    vi.unstubAllGlobals();
  });

  it("re-runs an effect that read it when the root attribute changes", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    }));
    const seen: boolean[] = [];
    const cleanup = $effect.root(() => {
      $effect(() => {
        seen.push(prefersReducedMotion());
      });
    });
    flushSync();

    document.documentElement.setAttribute(REDUCED_MOTION_ATTRIBUTE, "reduce");
    // MutationObserver callbacks are delivered as a microtask.
    await Promise.resolve();
    flushSync();
    cleanup();

    expect(seen).toEqual([false, true]);
  });
});
