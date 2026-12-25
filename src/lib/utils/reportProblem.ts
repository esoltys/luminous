/**
 * "Report a problem", the same from Help and from Settings > About: saves the
 * diagnostics file, shows it in the file manager, and opens the bug form with
 * the technical details filled in. The user attaches the file and submits.
 */
import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";
import { openExternalUrl } from "./openExternalUrl";
import { bugReportUrl } from "./supportLinks";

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
    const file = report.file.split(/[\\/]/).pop()!;
    toastStore.show(i18n.t("help.reportSaved", { file }), "info");
  } else {
    toastStore.show(i18n.t("help.reportSavedNotShown", { path: report.file }), "warning");
  }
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
