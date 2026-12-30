import { getVersion } from "@tauri-apps/api/app";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { i18n } from "../stores/i18n.svelte";
import { updateModalStore } from "../stores/updateModal.svelte";
import { firstRunSkipped } from "./firstRunSkipped";

const LAUNCHED_VERSION_KEY = "launched_version";

/**
 * Records the running version and, after an upgrade from a recorded one (never on first run),
 * shows what's new (#2691).
 */
export async function announceUpgrade(): Promise<void> {
  let appVersion = "";
  try {
    appVersion = await getVersion();
  } catch {
    return; // Not in a Tauri context.
  }
  if (!appVersion) return;
  await appSettingsStore.init();
  // Skip when settings failed to load so launched_version is never overwritten unread.
  if (!appSettingsStore.loaded) return;
  const previousVersion = appSettingsStore.get(LAUNCHED_VERSION_KEY);
  if (previousVersion === appVersion) return;
  // LUMINOUS_SKIP_FIRST_RUN skips both the modal and the record, so the profile stays untouched.
  if (await firstRunSkipped()) return;
  appSettingsStore.set(LAUNCHED_VERSION_KEY, appVersion);
  if (previousVersion) {
    await updateModalStore.showForVersion(appVersion, i18n.currentLocale);
  }
}
