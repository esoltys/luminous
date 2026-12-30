/**
 * The app setting that retires the "add-ons have moved" notice on Settings → UI themes. Set by
 * dismissing the notice or by opening Supporting Luminous; delete both with the notice (#3389).
 */
import { appSettingsStore } from "../stores/appSettings.svelte";

const KEY = "addons_moved_notice_done";

export async function addonsMovedNoticeDone(): Promise<boolean> {
  await appSettingsStore.init();
  // Default to retired if settings failed to load so the notice never flashes.
  return appSettingsStore.loaded ? appSettingsStore.getBoolean(KEY, false) : true;
}

export function retireAddonsMovedNotice(): void {
  appSettingsStore.set(KEY, "true");
}
