import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { createFeedToggle } from "./feedToggle";

/** The frequency range the rows span on a log scale; mirrors `crates/luminous-audio/src/detail.rs`. */
export const DETAIL_LOW_HZ = 20;
export const DETAIL_HIGH_HZ = 20_000;

/**
 * One `detail-data` event: the backend's `luminous_audio::DetailFrame`. Levels are measured
 * before master volume, so neither the volume slider nor mute changes them.
 */
export interface DetailFrame {
  /** 128 log-spaced levels from `DETAIL_LOW_HZ` to `DETAIL_HIGH_HZ`, lowest first: 0 at -60 dBFS or less, 1 at full scale. */
  rows: number[];
}

/**
 * Calls `handler` with each detail frame (~30 a second while playing). Data only arrives
 * while someone holds the feed with `acquireDetail`.
 */
export function listenDetail(handler: (frame: DetailFrame) => void): Promise<UnlistenFn> {
  return listen<DetailFrame>("detail-data", (event) => handler(event.payload));
}

const detail = createFeedToggle("set_detail_enabled");

export const acquireDetail = detail.acquire;
export const releaseDetail = detail.release;
