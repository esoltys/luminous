/**
 * Support actions launched from Help: reporting a problem (saves diagnostics,
 * shows the file, opens the bug form) and sending feedback (opens the
 * account-free form with version and system details prefilled).
 */
import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";
import { openExternalUrl } from "./openExternalUrl";
import { fileName } from "./pathUtils";
import { bugReportUrl, feedbackFormUrl } from "./supportLinks";

/** Mirrors `ProblemReport` in src-tauri/src/problem_report.rs. */
interface ProblemReport {
  environment: string;
  file: string | null;
  shown: boolean;
}

let running: Promise<void> | null = null;

/** Prepares and opens a report; a second click while one is running joins it. */
export function reportProblem(): Promise<void> {
  running ??= run().finally(() => (running = null));
  return running;
}

async function run() {
  let report: ProblemReport | null = null;
  try {
    report = await invoke<ProblemReport>("prepare_problem_report", { gpu: webviewGpu() });
  } catch (err) {
    console.error("Failed to prepare a problem report:", err);
  }
  // The form opens whatever happened to the file.
  await openExternalUrl(bugReportUrl(report?.environment));
  tellUser(report);
}

function tellUser(report: ProblemReport | null) {
  if (!report?.file) {
    toastStore.show(i18n.t("help.reportNotSaved"), "error");
  } else if (report.shown) {
    const file = fileName(report.file);
    toastStore.show(i18n.t("help.reportSaved", { file }), "info");
  } else {
    toastStore.show(i18n.t("help.reportSavedNotShown", { path: report.file }), "warning");
  }
}

/** Opens the feedback form with the version and system filled in when available. */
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

/** The graphics card the webview draws with, which only the webview can name. */
export function webviewGpu(): string | null {
  try {
    const gl = document.createElement("canvas").getContext("webgl");
    if (!gl) return null;
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    const name = gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    return typeof name === "string" ? name : null;
  } catch {
    return null;
  }
}
