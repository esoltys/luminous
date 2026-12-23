import { i18n } from "./i18n.svelte";
import type { FileFailure } from "../types";
import type { ToastAction } from "./toast.svelte";

/** One row of the failed-files dialog. */
export interface ListedFailure {
  path: string;
  /** What to call it, when its path isn't the best name. */
  label?: string;
  /** Locale key saying why, and what to do. */
  reasonKey: string;
  /** The raw error, copied with the list but not shown. */
  message: string;
}

export function listedFailures(failures: FileFailure[]): ListedFailure[] {
  return failures.map(({ path, reason, message }) => ({
    path,
    reasonKey: `fileFailure.${reason}`,
    message,
  }));
}

/** The failed-files dialog, open while `shown` is set. */
class FailureListStore {
  shown = $state<{ title: string; failures: ListedFailure[] } | null>(null);

  /** A notification button that opens the dialog. */
  action(title: string, failures: ListedFailure[]): ToastAction {
    return {
      label: i18n.t("common.showFailedFiles"),
      onClick: () => (this.shown = { title, failures }),
    };
  }
}

export const failureListStore = new FailureListStore();
