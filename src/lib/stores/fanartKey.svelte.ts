import { invoke } from "@tauri-apps/api/core";

interface FanartKeyStatus {
  has_env_key: boolean;
  has_build_key: boolean;
  has_custom_key: boolean;
}

/**
 * Which fanart.tv API key is in effect (the user's own, the environment's or the build's).
 * The Integrations overview card and the fanart.tv panel both read it; the panel calls
 * `refresh()` after validating or clearing a key so the card follows at once.
 */
class FanartKeyStore {
  status = $state<FanartKeyStatus>({
    has_env_key: false,
    has_build_key: false,
    has_custom_key: false,
  });

  async refresh() {
    try {
      this.status = await invoke<FanartKeyStatus>("get_fanart_key_status");
    } catch {
      try {
        const hasEnv = await invoke<boolean>("has_fanart_env_key");
        this.status = { ...this.status, has_env_key: hasEnv };
      } catch (e) {
        console.error("Failed to check fanart.tv env key:", e);
      }
    }
  }
}

export const fanartKeyStore = new FanartKeyStore();
