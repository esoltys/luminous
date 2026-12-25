import { describe, it, expect, afterEach, vi } from "vitest";
import {
  escapeFallbackAction,
  immersiveViewForShortcut,
  installKeylessKeydownGuard,
  isFallbackEscape,
  shouldSkipGlobalShortcut,
  visualizerStepForKey,
} from "./globalShortcuts";

describe("installKeylessKeydownGuard", () => {
  let uninstall: (() => void) | undefined;
  const added: Array<[EventTarget, EventListener, boolean]> = [];

  afterEach(() => {
    uninstall?.();
    for (const [target, listener, capture] of added.splice(0)) {
      target.removeEventListener("keydown", listener, capture);
    }
    document.body.innerHTML = "";
  });

  /**
   * Listen on an inner input and each of its ancestors, in both phases, and only then
   * install the guard, so it can't pass by having been registered first.
   */
  function listenEverywhere() {
    document.body.innerHTML = "<div><input /></div>";
    const input = document.querySelector("input")!;
    const heard = vi.fn();
    for (const target of [input, input.parentElement!, document.body, document, window]) {
      for (const capture of [false, true]) {
        // The guard shares the window's capture phase, where registration order decides.
        if (target === window && capture) continue;
        const listener = () => heard();
        target.addEventListener("keydown", listener, capture);
        added.push([target, listener, capture]);
      }
    }
    uninstall = installKeylessKeydownGuard();
    return { input, heard };
  }

  it("keeps a keydown with no key from every other handler", () => {
    const { input, heard } = listenEverywhere();
    input.dispatchEvent(new Event("keydown", { bubbles: true }));
    expect(heard).not.toHaveBeenCalled();
  });

  it("lets a keydown with a key through", () => {
    const { input, heard } = listenEverywhere();
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "f", bubbles: true }));
    expect(heard).toHaveBeenCalledTimes(added.length);
  });

  it("stops guarding once uninstalled", () => {
    const { input, heard } = listenEverywhere();
    uninstall!();
    input.dispatchEvent(new Event("keydown", { bubbles: true }));
    expect(heard).toHaveBeenCalled();
  });
});

describe("shouldSkipGlobalShortcut", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  /** Dispatch a keydown on `target` and report what the window-level check decides. */
  function skipped(target: HTMLElement, init: KeyboardEventInit = {}): boolean {
    let result: boolean | undefined;
    const listener = (e: KeyboardEvent) => (result = shouldSkipGlobalShortcut(e));
    window.addEventListener("keydown", listener);
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true, ...init }),
    );
    window.removeEventListener("keydown", listener);
    return result!;
  }

  it("handles an arrow key on a plain element", () => {
    const div = document.body.appendChild(document.createElement("div"));
    expect(skipped(div)).toBe(false);
  });

  it("leaves a key a focused control already handled", () => {
    const node = document.body.appendChild(document.createElement("div"));
    node.tabIndex = 0;
    node.addEventListener("keydown", (e) => e.preventDefault());
    expect(skipped(node)).toBe(true);
  });

  it("leaves keys typed into an editable field", () => {
    const input = document.body.appendChild(document.createElement("input"));
    expect(skipped(input)).toBe(true);
  });

  it("ignores auto-repeat", () => {
    const div = document.body.appendChild(document.createElement("div"));
    expect(skipped(div, { repeat: true })).toBe(true);
  });
});

describe("visualizerStepForKey (#2245)", () => {
  const step = (init: KeyboardEventInit) =>
    visualizerStepForKey(new KeyboardEvent("keydown", init));

  it("maps [ to the previous visualizer and ] to the next", () => {
    expect(step({ key: "[" })).toBe(-1);
    expect(step({ key: "]" })).toBe(1);
  });

  it("accepts AltGr (Ctrl+Alt), which types the brackets on some layouts", () => {
    expect(step({ key: "[", ctrlKey: true, altKey: true })).toBe(-1);
  });

  it("leaves Ctrl+[ / Ctrl+] (Back / Forward), Cmd and other keys alone", () => {
    expect(step({ key: "[", ctrlKey: true })).toBe(0);
    expect(step({ key: "]", metaKey: true })).toBe(0);
    expect(step({ key: "ArrowRight" })).toBe(0);
  });
});

describe("isFallbackEscape", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  function checkEscape(
    target: HTMLElement,
    init: KeyboardEventInit = {},
    prevent = false,
  ): boolean {
    let result: boolean | undefined;
    const listener = (e: KeyboardEvent) => {
      if (prevent) e.preventDefault();
      result = isFallbackEscape(e);
    };
    window.addEventListener("keydown", listener);
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true, ...init }),
    );
    window.removeEventListener("keydown", listener);
    return result!;
  }

  it("accepts a plain unmodified Escape on a non-editable element", () => {
    const div = document.body.appendChild(document.createElement("div"));
    expect(checkEscape(div)).toBe(true);
  });

  it("rejects modified Escape, repeat, and non-Escape keys", () => {
    const div = document.body.appendChild(document.createElement("div"));
    expect(checkEscape(div, { ctrlKey: true })).toBe(false);
    expect(checkEscape(div, { metaKey: true })).toBe(false);
    expect(checkEscape(div, { altKey: true })).toBe(false);
    expect(checkEscape(div, { shiftKey: true })).toBe(false);
    expect(checkEscape(div, { repeat: true })).toBe(false);
    expect(checkEscape(div, { key: "Enter" })).toBe(false);
  });

  it("rejects Escape inside editable fields or when already defaultPrevented", () => {
    const input = document.body.appendChild(document.createElement("input"));
    expect(checkEscape(input)).toBe(false);

    const div = document.body.appendChild(document.createElement("div"));
    expect(checkEscape(div, {}, true)).toBe(false);
  });
});

describe("immersiveViewForShortcut", () => {
  const viewFor = (init: KeyboardEventInit) =>
    immersiveViewForShortcut(new KeyboardEvent("keydown", init));

  it("maps Ctrl+2 and Cmd+2 to cover", () => {
    expect(viewFor({ key: "2", ctrlKey: true })).toBe("cover");
    expect(viewFor({ key: "2", metaKey: true })).toBe("cover");
  });

  it("maps Ctrl+4 and Cmd+4 to visualizer", () => {
    expect(viewFor({ key: "4", ctrlKey: true })).toBe("visualizer");
    expect(viewFor({ key: "4", metaKey: true })).toBe("visualizer");
  });

  it("allows Shift with Ctrl+digit for layouts like AZERTY", () => {
    expect(viewFor({ key: "2", ctrlKey: true, shiftKey: true })).toBe("cover");
    expect(viewFor({ key: "4", ctrlKey: true, shiftKey: true })).toBe("visualizer");
  });

  it("ignores AltGr (Ctrl+Alt) and unmodified or unrelated keys", () => {
    expect(viewFor({ key: "2", ctrlKey: true, altKey: true })).toBeNull();
    expect(viewFor({ key: "4", ctrlKey: true, altKey: true })).toBeNull();
    expect(viewFor({ key: "2" })).toBeNull();
    expect(viewFor({ key: "4" })).toBeNull();
    expect(viewFor({ key: "1", ctrlKey: true })).toBeNull();
    expect(viewFor({ key: "3", ctrlKey: true })).toBeNull();
  });
});

describe("escapeFallbackAction", () => {
  const esc = (init: KeyboardEventInit = {}) =>
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true, ...init });

  it("exits fullscreen when fullscreen is active", () => {
    expect(
      escapeFallbackAction(esc(), {
        isFullscreen: true,
        immersiveMode: false,
        canToggleImmersive: true,
      }),
    ).toBe("exitFullscreen");
  });

  it("prioritizes exiting fullscreen over immersive mode when both are active", () => {
    expect(
      escapeFallbackAction(esc(), {
        isFullscreen: true,
        immersiveMode: true,
        canToggleImmersive: true,
      }),
    ).toBe("exitFullscreen");
  });

  it("exits immersive mode when not in fullscreen and immersive can be toggled", () => {
    expect(
      escapeFallbackAction(esc(), {
        isFullscreen: false,
        immersiveMode: true,
        canToggleImmersive: true,
      }),
    ).toBe("exitImmersive");
  });

  it("returns null when immersive mode is forced (canToggleImmersive is false)", () => {
    expect(
      escapeFallbackAction(esc(), {
        isFullscreen: false,
        immersiveMode: true,
        canToggleImmersive: false,
      }),
    ).toBeNull();
  });

  it("returns null when neither fullscreen nor immersive mode is active", () => {
    expect(
      escapeFallbackAction(esc(), {
        isFullscreen: false,
        immersiveMode: false,
        canToggleImmersive: true,
      }),
    ).toBeNull();
  });

  it("returns null when Escape was already prevented or modified", () => {
    const prevented = esc();
    prevented.preventDefault();
    expect(
      escapeFallbackAction(prevented, {
        isFullscreen: false,
        immersiveMode: true,
        canToggleImmersive: true,
      }),
    ).toBeNull();

    expect(
      escapeFallbackAction(esc({ shiftKey: true }), {
        isFullscreen: false,
        immersiveMode: true,
        canToggleImmersive: true,
      }),
    ).toBeNull();
  });
});
