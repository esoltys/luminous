import { invoke } from "@tauri-apps/api/core";
import type { FfmpegStatus } from "../types";

/**
 * Whether and where FFmpeg was found on this machine (#2568) — checked at startup
 * so Audio Health repair actions can gate FFmpeg-backed fixes and Settings → Integrations
 * can display the resolved path and version.
 */
class FfmpegStore {
  available = $state(false);
  path = $state<string | null>(null);
  version = $state<string | null>(null);
  private initialized = false;

  async init() {
    if (this.initialized) return;
    this.initialized = true;
    await this.refresh();
  }

  async refresh() {
    try {
      const status = await invoke<FfmpegStatus>("get_ffmpeg_status");
      this.available = status.available;
      this.path = status.path;
      this.version = status.version;
    } catch (err) {
      console.error("Failed to check FFmpeg availability:", err);
      this.available = false;
      this.path = null;
      this.version = null;
    }
  }
}

export const ffmpegStore = new FfmpegStore();
