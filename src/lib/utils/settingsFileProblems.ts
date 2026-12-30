/**
 * Says when a settings file couldn't be read, at launch or after an edit. The
 * file is left alone; the backend keeps the last values.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { i18n } from "../stores/i18n.svelte";
import { toastStore } from "../stores/toast.svelte";
import { fileName } from "./pathUtils";

interface SettingsFileProblem {
  path: string;
  line: number;
  message: string;
}

/** Starts reporting problems; returns the function that stops it. */
export function watchSettingsFileProblems(): () => void {
  const shown = new Set<string>();
  const report = (problems: SettingsFileProblem[] | null | undefined) => {
    for (const problem of problems ?? []) {
      const id = `${problem.path}:${problem.line}:${problem.message}`;
      if (shown.has(id)) continue;
      shown.add(id);
      const file = fileName(problem.path);
      const text =
        problem.line > 0
          ? i18n.t("settingsFiles.unreadableLine", { file, line: problem.line })
          : i18n.t("settingsFiles.unusable", { file });
      toastStore.error(text, `${problem.path}: ${problem.message}`);
    }
  };

  const unlisten = listen<SettingsFileProblem[]>("settings-file-problems", (event) =>
    report(event.payload),
  );
  void invoke<SettingsFileProblem[]>("get_settings_file_problems")
    .then(report)
    .catch((e) => console.error("Failed to check the settings files:", e));
  return () => void unlisten.then((stop) => stop()).catch(() => {});
}
