import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { flushSync } from "svelte";
import RightPanelHost from "./RightPanelHost.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { i18n } from "../stores/i18n.svelte";
import { PANEL_RESIZE_STEP_PX, PLAYER_DOCK_CLEARANCE_PX } from "../constants";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

const OPEN_DELAY_MS = 120;
const CLOSE_DELAY_MS = 250;

describe("RightPanelHost.svelte", () => {
  beforeEach(async () => {
    vi.useFakeTimers();
    localStorage.clear();
    await i18n.setLocale("en-CA");
    windowLayoutStore.viewportWidth = 1400;
    windowLayoutStore.rightPanelOpen = true;
    windowLayoutStore.setRightPanelPinned(true);
    windowLayoutStore.setRightPanelWidth(288);
  });

  afterEach(async () => {
    await i18n.setLocale("en-CA");
    vi.useRealTimers();
  });

  function renderUnpinned(props: { dockVisible?: boolean } = {}) {
    windowLayoutStore.setRightPanelPinned(false);
    windowLayoutStore.setRightPanelPeeking(false);
    const view = render(RightPanelHost, { props });
    flushSync();
    return view;
  }

  function overlayOf(container: HTMLElement): HTMLElement {
    return container.ownerDocument.querySelector<HTMLElement>(".shadow-2xl")!;
  }

  it("docks the panel with an unpin button while pinned, and shows no notch", () => {
    const { getByRole, queryByRole } = render(RightPanelHost);
    expect(getByRole("button", { name: /unpin info sidebar/i })).toBeInTheDocument();
    expect(queryByRole("group", { name: /info sidebar/i })).toBeNull();
  });

  it("shows only the notch while unpinned, and its info button pins the sidebar", async () => {
    const { getByRole, queryByRole } = renderUnpinned();
    const notch = getByRole("group", { name: /info sidebar/i });
    expect(notch).toBeInTheDocument();
    expect(notch).toHaveClass("absolute", "end-0");
    expect(notch).toHaveStyle({ width: "30px", height: "34px" });
    expect(notch.style.clipPath).toContain("path(");
    expect(notch.querySelector("svg path[d]")).not.toBeNull();
    expect(queryByRole("separator")).toBeNull();

    await fireEvent.click(getByRole("button", { name: /^pin info sidebar/i }));
    expect(windowLayoutStore.rightPanelPinned).toBe(true);
    expect(windowLayoutStore.rightPanelOpen).toBe(true);
  });

  it("opens the overlay after the pointer rests on the notch, not on a brief pass", async () => {
    const { getByRole } = renderUnpinned();
    const rail = getByRole("group", { name: /info sidebar/i });

    await fireEvent.pointerEnter(rail);
    await fireEvent.pointerLeave(rail);
    vi.advanceTimersByTime(OPEN_DELAY_MS * 2);
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);

    await fireEvent.pointerEnter(rail);
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);
  });

  it("closes a hover-opened overlay after the pointer leaves it, unless it comes back", async () => {
    const { getByRole, container } = renderUnpinned();
    await fireEvent.pointerEnter(getByRole("group", { name: /info sidebar/i }));
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    flushSync();
    const overlay = overlayOf(container);

    await fireEvent.pointerLeave(overlay);
    vi.advanceTimersByTime(CLOSE_DELAY_MS - 50);
    await fireEvent.pointerEnter(overlay);
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);

    await fireEvent.pointerLeave(overlay);
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);
  });

  it("closes on Escape, or when the window loses focus", async () => {
    const { getByRole } = renderUnpinned();
    const rail = getByRole("group", { name: /info sidebar/i });
    await fireEvent.pointerEnter(rail);
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);

    windowLayoutStore.setRightPanelPeeking(true);
    flushSync();
    await fireEvent.blur(window);
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);
  });

  it("does not reopen after Escape while the pointer is still resting on the notch", async () => {
    const { getByRole } = renderUnpinned();
    const rail = getByRole("group", { name: /info sidebar/i });
    await fireEvent.pointerEnter(rail);
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);

    await fireEvent.keyDown(window, { key: "Escape" });
    flushSync();
    // Removing the overlay uncovers the rail, which sees the pointer enter again.
    await fireEvent.pointerEnter(getByRole("group", { name: /info sidebar/i }));
    vi.advanceTimersByTime(OPEN_DELAY_MS * 2);
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);

    await fireEvent.pointerMove(document.body);
    await fireEvent.pointerEnter(getByRole("group", { name: /info sidebar/i }));
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);
  });

  it("closes the overlay on a click outside it but not inside it", async () => {
    const { container } = renderUnpinned();
    windowLayoutStore.setRightPanelPeeking(true);
    flushSync();
    const overlay = overlayOf(container);

    await fireEvent.pointerDown(overlay);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);
    await fireEvent.pointerDown(container.ownerDocument.body);
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);
  });

  it("does not close while the resize handle is being dragged", async () => {
    const { getByRole, container } = renderUnpinned();
    await fireEvent.pointerEnter(getByRole("group", { name: /info sidebar/i }));
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    flushSync();
    const overlay = overlayOf(container);

    await fireEvent.pointerDown(getByRole("separator"), { clientX: 500 });
    await fireEvent.pointerLeave(overlay);
    vi.advanceTimersByTime(CLOSE_DELAY_MS * 2);
    expect(windowLayoutStore.rightPanelPeeking).toBe(true);
    await fireEvent.pointerUp(window);
  });

  it("renders nothing below the right-panel breakpoint", () => {
    windowLayoutStore.viewportWidth = 500;
    const { queryByRole } = renderUnpinned();
    expect(queryByRole("group", { name: /info sidebar/i })).toBeNull();
    expect(queryByRole("separator")).toBeNull();
  });

  it("applies notch-surface and glass-surface on the unpinned notch to match the left sidebar", () => {
    const { getByRole } = renderUnpinned();
    const notch = getByRole("group", { name: /info sidebar/i });
    expect(notch).toHaveClass("notch-surface");
    expect(notch).toHaveClass("glass-surface");
  });

  it("vertically centers the notch between the top bar and player dock when dockVisible is true", () => {
    const withoutDock = renderUnpinned({ dockVisible: false });
    expect(withoutDock.getByRole("group", { name: /info sidebar/i }).style.top).toBe("50%");
    withoutDock.unmount();

    const withDock = renderUnpinned({ dockVisible: true });
    expect(withDock.getByRole("group", { name: /info sidebar/i }).style.top).toBe(
      `calc(50% - ${PLAYER_DOCK_CLEARANCE_PX / 2}px)`,
    );
  });

  it("mirrors the notch curve, overlay edge, and resize direction in RTL locales", async () => {
    const ltrView = renderUnpinned();
    const ltrNotch = ltrView.getByRole("group", { name: /info sidebar/i });
    const ltrPath = ltrNotch.querySelector("svg path")!.getAttribute("d")!;
    expect(ltrPath.startsWith("M 30 0")).toBe(true);
    ltrView.unmount();

    await i18n.setLocale("ar");
    const rtlView = renderUnpinned();
    const rtlNotch = rtlView.getByRole("group", { name: i18n.t("topNav.rightPanelRail") });
    expect(rtlNotch).toHaveClass("end-0");
    const rtlPath = rtlNotch.querySelector("svg path")!.getAttribute("d")!;
    expect(rtlPath.startsWith("M 0 0")).toBe(true);
    expect(rtlNotch.style.clipPath).toContain("M 0 0");

    windowLayoutStore.setRightPanelPeeking(true);
    flushSync();
    const overlay = overlayOf(rtlView.container);
    expect(overlay).toHaveClass("end-0");

    // In RTL the panel sits on the left edge, so dragging right (positive dx) widens it
    // and ArrowRight widens it (while ArrowLeft shrinks it).
    const sep = rtlView.getByRole("separator");
    await fireEvent.pointerDown(sep, { clientX: 300 });
    await fireEvent.pointerMove(window, { clientX: 340 });
    await fireEvent.pointerUp(window);
    expect(windowLayoutStore.rightPanelWidth).toBe(328);

    await fireEvent.keyDown(sep, { key: "ArrowRight" });
    expect(windowLayoutStore.rightPanelWidth).toBe(328 + PANEL_RESIZE_STEP_PX);
    await fireEvent.keyDown(sep, { key: "ArrowLeft" });
    expect(windowLayoutStore.rightPanelWidth).toBe(328);
  });
});
