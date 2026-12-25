import type { ImmersiveView } from "../stores/windowLayout.svelte";

/**
 * Drops any keydown that has no `key`, so the app's handlers don't each have to guard `event.key` (#3290). Such events have been logged, though what
 * sends them is unknown.
 *
 * Listens in the window's capture phase, which runs ahead of every listener on an
 * element inside the window, bubbling or capturing. Returns the uninstaller.
 */
export function installKeylessKeydownGuard(): () => void {
  const guard = (event: KeyboardEvent) => {
    if (!event.key) event.stopImmediatePropagation();
  };
  window.addEventListener("keydown", guard, true);
  return () => window.removeEventListener("keydown", guard, true);
}

/**
 * Whether a window-level playback shortcut (Space, arrows) should leave this
 * keydown alone: a repeat, a key typed into an editable field, or a key a
 * focused control already handled — it claims the key with `preventDefault()`
 * (e.g. the arrow keys that nudge a parametric EQ node).
 */
export function shouldSkipGlobalShortcut(event: KeyboardEvent): boolean {
  if (event.repeat || event.defaultPrevented) return true;
  const target = event.target;
  if (!(target instanceof HTMLElement)) return false;
  return target.closest("input, textarea, select, [contenteditable]") !== null;
}

/**
 * Whether a keydown is an unmodified, unhandled Escape key that a window-level
 * fallback (such as exiting fullscreen or immersive mode) may claim.
 */
export function isFallbackEscape(event: KeyboardEvent): boolean {
  if (event.key !== "Escape") return false;
  if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return false;
  return !shouldSkipGlobalShortcut(event);
}

export type EscapeFallbackAction = "exitFullscreen" | "exitImmersive" | null;

/**
 * Resolves which window-level mode an unhandled Escape keydown should exit,
 * if any. Fullscreen takes precedence over immersive mode so a single Escape
 * while fullscreen + immersive exits fullscreen first, and a subsequent Escape
 * exits immersive mode.
 */
export function escapeFallbackAction(
  event: KeyboardEvent,
  state: { isFullscreen: boolean; immersiveMode: boolean; canToggleImmersive: boolean },
): EscapeFallbackAction {
  if (!isFallbackEscape(event)) return null;
  if (state.isFullscreen) return "exitFullscreen";
  if (state.immersiveMode && state.canToggleImmersive) return "exitImmersive";
  return null;
}

/**
 * The visualizer step a keydown asks for: `[` is the previous preset (-1), `]` the next (1),
 * anything else 0 (#2245). Matched by character, so it follows the keyboard layout. AltGr
 * (Ctrl+Alt on Windows) types the brackets on some layouts and counts; a plain Ctrl+[ /
 * Ctrl+] is Back / Forward and doesn't.
 */
export function visualizerStepForKey(event: KeyboardEvent): -1 | 0 | 1 {
  if (event.metaKey || (event.ctrlKey && !event.altKey)) return 0;
  if (event.key === "[") return -1;
  if (event.key === "]") return 1;
  return 0;
}

/**
 * The immersive view toggled by a Ctrl/Cmd+digit layout shortcut (`Ctrl+2` for
 * album art cover, `Ctrl+4` for the visualizer), or `null` for any other key.
 */
export function immersiveViewForShortcut(event: KeyboardEvent): ImmersiveView | null {
  if (!(event.ctrlKey || event.metaKey)) return null;
  // AltGr arrives as Ctrl+Alt on Windows; never treat it as a Ctrl shortcut.
  if (event.ctrlKey && event.altKey) return null;
  if (event.key === "2") return "cover";
  if (event.key === "4") return "visualizer";
  return null;
}
