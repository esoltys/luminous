import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { createFeedToggle } from "./feedToggle";

/**
 * One `pcm-data` event: the backend's `luminous_audio::PcmFrame`. The newest 1,024
 * samples of each channel at no more than 44.1 kHz, taken before master volume, as
 * bytes centred on 128.
 */
export interface PcmFrame {
  left: number[];
  right: number[];
}

/**
 * Calls `handler` with each PCM frame (~30 a second while playing). Data only arrives
 * while someone holds the feed with `acquirePcm`.
 */
export function listenPcm(handler: (frame: PcmFrame) => void): Promise<UnlistenFn> {
  return listen<PcmFrame>("pcm-data", (event) => handler(event.payload));
}

const pcm = createFeedToggle("set_pcm_enabled");

export const acquirePcm = pcm.acquire;
export const releasePcm = pcm.release;
