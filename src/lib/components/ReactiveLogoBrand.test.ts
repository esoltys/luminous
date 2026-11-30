import "@testing-library/jest-dom";
import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import { listen } from "@tauri-apps/api/event";
import ReactiveLogoBrand from "./ReactiveLogoBrand.svelte";
import { playerStore } from "../stores/player.svelte";
import { MARK_COLORS, SWOOSH_PATH } from "../utils/logoMark";
import type { SpectrumFrame } from "../utils/spectrumEnable";

let reducedMotion = false;
vi.mock("../utils/motion", () => ({ prefersReducedMotion: () => reducedMotion }));

/** Renders the playing logo and returns a way to send it spectrum frames. */
async function renderPlaying() {
  let send: ((frame: SpectrumFrame) => void) | undefined;
  vi.mocked(listen).mockImplementation(async (event, cb) => {
    if (event === "spectrum-data") {
      send = (frame) => (cb as (e: { payload: SpectrumFrame }) => void)({ payload: frame });
    }
    return () => {};
  });
  playerStore.state = "playing";
  const view = render(ReactiveLogoBrand, { props: { size: "lg" } });
  await tick();
  await tick();
  const burstLayer = () =>
    view.container.querySelector('circle[data-layer="burst"]')
      ?.parentElement as unknown as SVGElement;
  const emit = async (frame: SpectrumFrame) => {
    send?.(frame);
    await tick();
  };
  return { emit, burstLayer };
}

/** The resting mark: the new icon's four parts, crisp, in brand colours. */
function expectRestingMark(container: HTMLElement) {
  const part = (name: string) => container.querySelector(`[data-part="${name}"]`);
  expect(part("disc")?.getAttribute("fill")).toBe(MARK_COLORS.disc);
  expect(part("ring")?.getAttribute("stroke")).toBe(MARK_COLORS.ring);
  expect(part("swoosh")?.getAttribute("d")).toBe(SWOOSH_PATH);
  expect(part("swoosh")?.getAttribute("fill")).toBe(MARK_COLORS.swoosh);
  expect(part("dot")?.getAttribute("fill")).toBe(MARK_COLORS.dot);
  // No glow, burst halo or blur filters at rest
  expect(container.querySelector("[data-layer]")).toBeNull();
  expect(container.querySelector("filter")).toBeNull();
}

describe("ReactiveLogoBrand.svelte", () => {
  beforeEach(() => {
    localStorage.clear();
    playerStore.state = "stopped";
    reducedMotion = false;
  });

  it("flares the coronal burst on a bass onset, then lets it fade", async () => {
    const { emit, burstLayer } = await renderPlaying();
    const quiet = new Array(32).fill(0);
    await emit({ bands: quiet, onset: 0 });
    const restOpacity = Number(burstLayer().style.opacity);
    const restTransform = burstLayer().style.transform;

    await emit({ bands: quiet, onset: 1 });
    expect(Number(burstLayer().style.opacity)).toBeGreaterThan(restOpacity + 0.5);
    expect(burstLayer().style.transform).not.toBe(restTransform);

    for (let i = 0; i < 10; i++) await emit({ bands: quiet, onset: 0 });
    expect(Number(burstLayer().style.opacity)).toBeCloseTo(restOpacity);
  });

  it("under reduced motion, a kick brightens the burst without growing it", async () => {
    reducedMotion = true;
    const { emit, burstLayer } = await renderPlaying();
    const quiet = new Array(32).fill(0);
    await emit({ bands: quiet, onset: 0 });
    const restTransform = burstLayer().style.transform;
    const restOpacity = Number(burstLayer().style.opacity);

    await emit({ bands: quiet, onset: 1 });
    expect(burstLayer().style.transform).toBe(restTransform);
    expect(Number(burstLayer().style.opacity)).toBeGreaterThan(restOpacity + 0.5);
  });

  it.each(["stopped", "paused"] as const)("renders the resting brand mark when %s", (state) => {
    playerStore.state = state;
    const { container } = render(ReactiveLogoBrand, { props: { size: "lg" } });
    expectRestingMark(container);
  });

  it("activates audio-reactive visualizer with theme accents and blur filters while playing", () => {
    playerStore.state = "playing";
    const { container } = render(ReactiveLogoBrand, { props: { size: "lg" } });

    // The swoosh re-targets to the theme accent, as a blurred plain/swollen pair
    const swooshes = container.querySelectorAll('path[data-layer="swoosh"]');
    expect([...swooshes].map((p) => p.getAttribute("stroke-width"))).toEqual(["0", "8"]);
    for (const swoosh of swooshes) {
      expect(swoosh.getAttribute("fill")).toBe("var(--color-accent)");
      expect(swoosh.getAttribute("filter")).toMatch(/^url\(#swooshBlur-/);
    }

    // The ring re-targets to the theme accent-hover, same treatment
    const rings = container.querySelectorAll('circle[data-layer="ring"]');
    expect([...rings].map((c) => c.getAttribute("stroke-width"))).toEqual(["5", "21"]);
    for (const ring of rings) {
      expect(ring.getAttribute("stroke")).toBe("var(--color-accent-hover)");
      expect(ring.getAttribute("filter")).toMatch(/^url\(#ringBlur-/);
    }

    // Ambient glow and burst halo are active, blurred, visible layers
    const glow = container.querySelector('circle[data-layer="glow"]');
    expect(glow?.getAttribute("filter")).toMatch(/^url\(#glowBlurOuter-/);
    expect(
      parseFloat((glow?.parentElement as unknown as SVGElement).style.opacity),
    ).toBeGreaterThan(0);

    const burst = container.querySelector('circle[data-layer="burst"]');
    expect(burst?.getAttribute("filter")).toMatch(/^url\(#burstBlur-/);
    expect(
      parseFloat((burst?.parentElement as unknown as SVGElement).style.opacity),
    ).toBeGreaterThan(0);
  });

  it("drives the playing layers only through transform and opacity, never SVG geometry", () => {
    playerStore.state = "playing";
    const { container } = render(ReactiveLogoBrand, { props: { size: "lg" } });

    // Blurred content is fixed-size; the audio reaches it only via layer style
    expect(container.querySelector('circle[data-layer="glow"]')?.getAttribute("r")).toBe("112");
    expect(container.querySelector('circle[data-layer="burst"]')?.getAttribute("r")).toBe("27.5");
    const glowLayer = container.querySelector('circle[data-layer="glow"]')
      ?.parentElement as unknown as SVGElement;
    expect(glowLayer.style.transform).toMatch(/^scale\(/);
  });

  it("returns to the resting mark when clicking the button to disable pulsing", async () => {
    playerStore.state = "playing";
    const { container, getByRole } = render(ReactiveLogoBrand, { props: { size: "lg" } });
    expect(container.querySelector('[data-layer="swoosh"]')).not.toBeNull();

    await fireEvent.click(getByRole("button"));

    expectRestingMark(container);
  });
});
