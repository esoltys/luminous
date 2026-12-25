/**
 * "Send feedback", the same from Help and from Settings > About: opens the
 * form that needs no account, with the version and system filled in.
 */
import { invoke } from "@tauri-apps/api/core";
import { openExternalUrl } from "./openExternalUrl";
import { feedbackFormUrl } from "./supportLinks";

export async function sendFeedback(): Promise<void> {
  let environment: string | undefined;
  try {
    environment = await invoke<string>("get_environment_line");
  } catch (err) {
    console.error("Failed to describe this system:", err);
  }
  // The form opens with or without the prefilled line.
  await openExternalUrl(feedbackFormUrl(environment));
}
