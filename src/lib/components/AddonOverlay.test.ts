import { describe, it, expect, vi, beforeEach } from "vitest";
import { render } from "@testing-library/svelte";
import { tick } from "svelte";

const listenMock = vi.hoisted(() => vi.fn(async () => () => {}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (...a: unknown[]) => (listenMock as any)(...a),
}));
const acquire = vi.fn();
const release = vi.fn();
vi.mock("../utils/spectrumEnable", async (importActual) => ({
  ...(await importActual<typeof import("../utils/spectrumEnable")>()),
  acquireSpectrum: () => acquire(),
  releaseSpectrum: () => release(),
}));

import AddonOverlay from "./AddonOverlay.svelte";
import { playerStore } from "../stores/player.svelte";
import type { AddonTheme } from "../stores/addons.svelte";

const base: AddonTheme = {
  id: "fixture-addon",
  name: "Fixture",
  colors: {} as AddonTheme["colors"],
  overlayEntry: "overlay.html",
};

function frameOf(container: HTMLElement): HTMLIFrameElement {
  return container.querySelector("iframe") as HTMLIFrameElement;
}

describe("AddonOverlay", () => {
  beforeEach(() => {
    acquire.mockClear();
    release.mockClear();
    listenMock.mockClear();
  });

  it("sandboxes the frame with scripts only, inert and hidden from AT", () => {
    const { container } = render(AddonOverlay, { addon: base });
    const frame = frameOf(container);
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.getAttribute("aria-hidden")).toBe("true");
    expect(frame.className).toContain("pointer-events-none");
    expect(frame.getAttribute("src")).toMatch(/luminous-addon.*\/fixture-addon\/overlay\.html$/);
  });

  it("posts state once the frame loads, then again when playback changes", async () => {
    const { container } = render(AddonOverlay, { addon: base });
    const frame = frameOf(container);
    const post = vi.fn();
    Object.defineProperty(frame, "contentWindow", { value: { postMessage: post } });
    frame.dispatchEvent(new Event("load"));
    await tick();
    expect(post.mock.calls.some(([m]) => m.kind === "size")).toBe(true);
    const states = () => post.mock.calls.map(([m]) => m).filter((m) => m.kind === "state");
    expect(states().at(-1)?.isPlaying).toBe(false);
    playerStore.state = "playing";
    await tick();
    expect(states().at(-1)?.isPlaying).toBe(true);
    expect(states().at(-1)?.luminousAddon).toBe(1);
    playerStore.positionNanosec = 5_000_000_000;
    await tick();
    expect(states().at(-1)?.positionMs).toBe(5000);
    expect(states().at(-1)?.palette).toBeDefined();
    playerStore.positionNanosec = 0;
    playerStore.state = "stopped";
  });

  it("acquires spectrum only when the manifest opts in, and releases on unmount", async () => {
    const plain = render(AddonOverlay, { addon: base });
    await tick();
    expect(acquire).not.toHaveBeenCalled();
    plain.unmount();

    const opted = render(AddonOverlay, { addon: { ...base, capabilities: ["spectrum"] } });
    await tick();
    expect(acquire).toHaveBeenCalledTimes(1);
    expect(listenMock).toHaveBeenCalledWith("spectrum-data", expect.any(Function));
    opted.unmount();
    expect(release).toHaveBeenCalledTimes(1);
  });

  it("mounts topOverlayEntry below the top navbar when slot='top' and includes resolved palette in state", async () => {
    const topAddon: AddonTheme = {
      ...base,
      overlayEntry: null,
      topOverlayEntry: "top.html",
      adaptToTheme: true,
    };
    const { container } = render(AddonOverlay, { addon: topAddon, slot: "top" });
    const frame = frameOf(container);
    expect(frame.getAttribute("data-addon-slot")).toBe("top");
    expect(frame.className).toContain("top-full");
    expect(frame.getAttribute("src")).toMatch(/luminous-addon.*\/fixture-addon\/top\.html$/);

    const post = vi.fn();
    Object.defineProperty(frame, "contentWindow", { value: { postMessage: post } });
    frame.dispatchEvent(new Event("load"));
    await tick();
    const stateMsg = post.mock.calls.map(([m]) => m).find((m) => m.kind === "state");
    expect(stateMsg?.palette).toBeDefined();
    expect(stateMsg?.palette.accent).toMatch(/^#/);
    expect(typeof stateMsg?.palette.isDark).toBe("boolean");
  });

  it("mounts cornerOverlayEntry at top-0 end-0 when slot='corner'", () => {
    const cornerAddon: AddonTheme = {
      ...base,
      overlayEntry: null,
      cornerOverlayEntry: "top.html",
      adaptToTheme: true,
    };
    const { container } = render(AddonOverlay, { addon: cornerAddon, slot: "corner" });
    const frame = frameOf(container);
    expect(frame.getAttribute("data-addon-slot")).toBe("corner");
    expect(frame.className).toContain("top-0");
    expect(frame.className).toContain("end-0");
    expect(frame.getAttribute("src")).toMatch(/luminous-addon.*\/fixture-addon\/top\.html$/);
  });

  it("mounts bottomCornerOverlayEntry at bottom-0 start-0 under the player bar when slot='bottom-corner'", () => {
    const cornerAddon: AddonTheme = {
      ...base,
      overlayEntry: null,
      bottomCornerOverlayEntry: "bottom-corner.html",
      adaptToTheme: true,
    };
    const { container } = render(AddonOverlay, { addon: cornerAddon, slot: "bottom-corner" });
    const frame = frameOf(container);
    expect(frame.getAttribute("data-addon-slot")).toBe("bottom-corner");
    expect(frame.className).toContain("bottom-0");
    expect(frame.className).toContain("start-0");
    expect(frame.className).toContain("z-30");
    expect(frame.getAttribute("src")).toMatch(
      /luminous-addon.*\/fixture-addon\/bottom-corner\.html$/,
    );
  });
});
