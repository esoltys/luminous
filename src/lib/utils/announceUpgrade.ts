import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { updateModalStore } from "../stores/updateModal.svelte";
import { firstRunSkipped } from "./firstRunSkipped";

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
  const settings = await invoke<Record<string, string>>("get_all_app_settings");
  // LUMINOUS_SKIP_FIRST_RUN skips both the modal and the record, so the profile stays untouched.
  if (!appVersion || !settings || settings.launched_version === appVersion) return;
  if (await firstRunSkipped()) return;
  invoke("set_app_setting", { key: "launched_version", value: appVersion });
  if (settings.launched_version) {
    await updateModalStore.showForVersion(appVersion, i18n.currentLocale);
  }
}
