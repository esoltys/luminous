/**
 * The app setting that retires the "add-ons have moved" notice on Settings → UI themes. Set by
 * dismissing the notice or by opening Supporting Luminous; delete both with the notice (#3389).
 */
import { invoke } from "@tauri-apps/api/core";

const KEY = "addons_moved_notice_done";

export async function addonsMovedNoticeDone(): Promise<boolean> {
  const settings = await invoke<Record<string, string>>("get_all_app_settings");
  return settings?.[KEY] === "true";
}

export function retireAddonsMovedNotice(): void {
  invoke("set_app_setting", { key: KEY, value: "true" }).catch((e) =>
    console.error("Failed to save that the add-ons notice was seen:", e),
  );
}
