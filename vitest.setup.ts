import "@testing-library/jest-dom/vitest";
import { afterAll, afterEach, vi } from "vitest";
import { clearPendingClickSwallow } from "./src/lib/utils/pointerDrag";

// A drag test leaves the helper's one-shot click guard armed (no real press follows to retract it).
afterEach(clearPendingClickSwallow);

// Mock localStorage for jsdom/happy-dom
const localStorageMock = (() => {
  let store: Record<string, string> = {};
  return {
    getItem: (key: string) => store[key] || null,
    setItem: (key: string, value: string) => {
      store[key] = value.toString();
    },
    removeItem: (key: string) => {
      delete store[key];
    },
    clear: () => {
      store = {};
    },
    key: (index: number) => Object.keys(store)[index] || null,
    get length() {
      return Object.keys(store).length;
    },
  };
})();

Object.defineProperty(globalThis, "localStorage", {
  value: localStorageMock,
  writable: true,
  configurable: true,
});

if (typeof window !== "undefined") {
  Object.defineProperty(window, "localStorage", {
    value: localStorageMock,
    writable: true,
    configurable: true,
  });
}

// Mock ResizeObserver for jsdom
if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

if (typeof window !== "undefined" && typeof (window as any).ResizeObserver === "undefined") {
  (window as any).ResizeObserver = globalThis.ResizeObserver;
}

const debugTauriMock = Boolean(process.env.DEBUG_TAURI_MOCK);

// Default replies come from the table shared with Storybook; a command with no
// fixture replies null. Tests override replies with `mockIpc` (src/lib/testing)
// rather than mocking this module again, which would drop the fixtures.
vi.mock("@tauri-apps/api/core", async () => {
  const { ipcFixture } = await import("./src/lib/testing/tauriFixtures");
  return {
    // Passed to vi.fn (not mockImplementation) so mockReset() restores it.
    invoke: vi.fn(async (cmd: string, args: unknown) => {
      if (debugTauriMock) {
        console.log(`[Tauri Mock Invoke] ${cmd}`, args);
      }
      return ipcFixture(cmd, args) ?? null;
    }),
    convertFileSrc: (path: string) => `asset://${path}`,
  };
});

// A store that fails to start logs and carries on half-initialized, so the test
// file would pass while testing nothing real behind it. Fail the file instead.
// Best effort: a store that fails after the file's last test goes unnoticed.
const initFailures = new Set<string>();
const consoleError = console.error;
console.error = (...args: unknown[]) => {
  if (typeof args[0] === "string" && args[0].startsWith("Failed to initialize")) {
    initFailures.add(`${args[0]} ${String(args[1])}`);
  }
  consoleError(...args);
};
afterAll(() => {
  if (initFailures.size > 0) {
    throw new Error(`Stores failed to start:\n${[...initFailures].join("\n")}`);
  }
});

vi.mock("@tauri-apps/api/event", () => {
  return {
    listen: vi.fn().mockImplementation(async (event, callback) => {
      if (debugTauriMock) {
        console.log(`[Tauri Mock Listen] registered for event: ${event}`);
      }
      // Return a mock unlisten function
      return () => {
        if (debugTauriMock) {
          console.log(`[Tauri Mock Unlisten] for event: ${event}`);
        }
      };
    }),
  };
});

// Mock Tauri updater plugin — defaults to "no update available"; tests override with
// vi.mocked(check).mockResolvedValueOnce(...) to simulate an available update.
vi.mock("@tauri-apps/plugin-updater", () => {
  return {
    check: vi.fn().mockResolvedValue(null),
  };
});

// Mock Tauri process plugin (used to restart the app after an in-place update install)
vi.mock("@tauri-apps/plugin-process", () => {
  return {
    relaunch: vi.fn().mockResolvedValue(undefined),
    exit: vi.fn().mockResolvedValue(undefined),
  };
});

// Mock Tauri window API (geometry tracking, window controls)
vi.mock("@tauri-apps/api/window", () => {
  const mockWindow = {
    onResized: vi.fn().mockResolvedValue(() => {}),
    onMoved: vi.fn().mockResolvedValue(() => {}),
    onCloseRequested: vi.fn().mockResolvedValue(() => {}),
    onFocusChanged: vi.fn().mockResolvedValue(() => {}),
    onScaleFactorChanged: vi.fn().mockResolvedValue(() => {}),
    onThemeChanged: vi.fn().mockResolvedValue(() => {}),
    innerSize: vi.fn().mockResolvedValue({ width: 1200, height: 800 }),
    outerSize: vi.fn().mockResolvedValue({ width: 1200, height: 800 }),
    innerPosition: vi.fn().mockResolvedValue({ x: 100, y: 100 }),
    outerPosition: vi.fn().mockResolvedValue({ x: 100, y: 100 }),
    isMaximized: vi.fn().mockResolvedValue(false),
    isMinimized: vi.fn().mockResolvedValue(false),
    isFullscreen: vi.fn().mockResolvedValue(false),
    isVisible: vi.fn().mockResolvedValue(true),
    isFocused: vi.fn().mockResolvedValue(true),
    setSize: vi.fn().mockResolvedValue(undefined),
    setPosition: vi.fn().mockResolvedValue(undefined),
    maximize: vi.fn().mockResolvedValue(undefined),
    unmaximize: vi.fn().mockResolvedValue(undefined),
    minimize: vi.fn().mockResolvedValue(undefined),
    unminimize: vi.fn().mockResolvedValue(undefined),
    setFullscreen: vi.fn().mockResolvedValue(undefined),
    show: vi.fn().mockResolvedValue(undefined),
    hide: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
    setFocus: vi.fn().mockResolvedValue(undefined),
  };
  return {
    getCurrentWindow: vi.fn(() => mockWindow),
    Window: vi.fn(() => mockWindow),
  };
});

// jsdom doesn't implement canvas rendering, so components that draw to a
// <canvas> (e.g. WaveformSeekBar) spam "not implemented" console noise on
// every render. Tests here only mount components, they don't assert on
// pixels, so a minimal no-op 2D context is enough to keep draw() calls from
// throwing/warning without pulling in the native `canvas` package.
if (typeof HTMLCanvasElement !== "undefined") {
  HTMLCanvasElement.prototype.getContext = vi.fn(() => ({
    save: vi.fn(),
    restore: vi.fn(),
    scale: vi.fn(),
    clearRect: vi.fn(),
    beginPath: vi.fn(),
    fill: vi.fn(),
    fillRect: vi.fn(),
    roundRect: vi.fn(),
    createLinearGradient: vi.fn(() => ({ addColorStop: vi.fn() })),
    fillStyle: "",
    globalAlpha: 1,
  })) as unknown as typeof HTMLCanvasElement.prototype.getContext;
}

// jsdom doesn't implement the Web Animations API, so components that call
// element.animate() for Svelte transitions/animations throw. Tests here
// don't assert on animation timing, so a minimal no-op stub is enough.
if (typeof Element !== "undefined" && !Element.prototype.animate) {
  Element.prototype.animate = vi.fn().mockReturnValue({
    finished: Promise.resolve(),
    cancel: () => {},
    addEventListener: () => {},
    removeEventListener: () => {},
  }) as any;
}
