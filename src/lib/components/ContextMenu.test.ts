import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import ContextMenu from "./ContextMenu.svelte";
import { playerStore } from "../stores/player.svelte";
import { PLAYER_DOCK_CLEARANCE_PX, VIEWPORT_EDGE_PADDING_PX } from "../constants";

const children = createRawSnippet(() => ({ render: () => "<span>item</span>" }));

function mockMenuHeight(height: number) {
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(height);
}

function menuTop(): number {
  const menu = document.querySelector<HTMLElement>('[role="menu"]')!;
  return parseFloat(menu.style.top);
}

describe("ContextMenu.svelte vertical placement", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    Object.defineProperty(window, "innerHeight", { value: 800, configurable: true });
    playerStore.currentSong = undefined;
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("clamps by the measured height", () => {
    mockMenuHeight(600);
    render(ContextMenu, { props: { x: 10, y: 700, onClose: vi.fn(), children } });
    expect(menuTop()).toBe(800 - 600 - VIEWPORT_EDGE_PADDING_PX);
  });

  it("keeps the menu above the player dock when a track is loaded", () => {
    mockMenuHeight(300);
    playerStore.currentSong = { id: 1 } as never;
    render(ContextMenu, { props: { x: 10, y: 790, onClose: vi.fn(), children } });
    expect(menuTop()).toBe(800 - 300 - PLAYER_DOCK_CLEARANCE_PX - VIEWPORT_EDGE_PADDING_PX);
  });

  it("never pushes the top edge off-screen when taller than the window", () => {
    mockMenuHeight(2000);
    render(ContextMenu, { props: { x: 10, y: 500, onClose: vi.fn(), children } });
    expect(menuTop()).toBe(VIEWPORT_EDGE_PADDING_PX);
  });
});

describe("ContextMenu.svelte keyboard navigation", () => {
  beforeEach(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    Object.defineProperty(window, "innerHeight", { value: 800, configurable: true });
    playerStore.currentSong = undefined;
  });

  afterEach(() => {
    document.body.innerHTML = "";
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  const navItems = createRawSnippet(() => ({
    render: () => `
      <div>
        <button role="menuitem">Play</button>
        <button role="menuitem" disabled>Unavailable</button>
        <button role="menuitemcheckbox" aria-checked="false">Queue</button>
        <button role="menuitem">Details</button>
      </div>
    `,
  }));

  it("focuses the menu on mount and navigates items with ArrowDown, ArrowUp, Home, and End", async () => {
    const opener = document.createElement("button");
    opener.textContent = "Card";
    document.body.appendChild(opener);
    opener.focus();

    render(ContextMenu, { props: { x: 10, y: 10, onClose: vi.fn(), children: navItems } });

    const menu = document.querySelector<HTMLElement>('[role="menu"]')!;
    expect(document.activeElement).toBe(menu);

    const enabled = Array.from(
      menu.querySelectorAll<HTMLElement>(
        '[role="menuitem"]:not([disabled]), [role="menuitemcheckbox"]',
      ),
    );

    await fireEvent.keyDown(window, { key: "ArrowDown" });
    expect(document.activeElement).toBe(enabled[0]);

    await fireEvent.keyDown(window, { key: "ArrowDown" });
    expect(document.activeElement).toBe(enabled[1]);

    await fireEvent.keyDown(window, { key: "End" });
    expect(document.activeElement).toBe(enabled[2]);

    await fireEvent.keyDown(window, { key: "ArrowDown" });
    expect(document.activeElement).toBe(enabled[0]);

    await fireEvent.keyDown(window, { key: "ArrowUp" });
    expect(document.activeElement).toBe(enabled[2]);

    await fireEvent.keyDown(window, { key: "Home" });
    expect(document.activeElement).toBe(enabled[0]);
  });

  it("restores focus to the opener on Escape, but not on outside click", async () => {
    const opener = document.createElement("button");
    document.body.appendChild(opener);
    opener.focus();

    const onClose = vi.fn();
    render(ContextMenu, { props: { x: 10, y: 10, onClose, children: navItems } });

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(opener);

    const other = document.createElement("button");
    document.body.appendChild(other);
    other.focus();
    await fireEvent.mouseDown(other);
    expect(onClose).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(other);
  });
});
