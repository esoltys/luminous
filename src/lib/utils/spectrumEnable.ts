import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { createFeedToggle } from "./feedToggle";

/** One `spectrum-data` event: the backend's `luminous_audio::VisualizerFrame`. */
export interface SpectrumFrame {
  /**
   * 32 log-spaced band levels, bass to treble, linear in dB: 0 at -60 dBFS or less, 1 at full
   * scale. Measured before master volume.
   */
  bands: number[];
  /** Strength in (0, 1] of the strongest bass onset since the previous frame; 0 means none. */
  onset: number;
}

/**
 * Calls `handler` with each spectrum frame (~30 a second while playing). Data only
 * arrives while someone holds the feed with `acquireSpectrum`, and stops after about two
 * seconds of silence (zero bands until then).
 */
export function listenSpectrum(handler: (frame: SpectrumFrame) => void): Promise<UnlistenFn> {
  return listen<SpectrumFrame>("spectrum-data", (event) => handler(event.payload));
}

// Shared by every consumer of "spectrum-data": AddonOverlay and VisualizerCanvas.
// See `createFeedToggle` for why it's reference-counted and debounced.
const spectrum = createFeedToggle("set_spectrum_enabled");

export const acquireSpectrum = spectrum.acquire;
export const releaseSpectrum = spectrum.release;
