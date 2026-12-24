import { invoke } from "@tauri-apps/api/core";

let cachedAnswer: Promise<boolean> | null = null;

/**
 * Whether this run hides the first-launch surfaces (welcome modal, walkthrough
 * tour, what's-new modal, sync setup walkthrough). The backend decides, from
 * `LUMINOUS_SKIP_FIRST_RUN`; callers hide the surface for the session and must
 * not record it as seen, so the same profile launched normally still shows it.
 * Resolves false when the backend can't cachedAnswer (tests, plain browser).
 */
export function firstRunSkipped(): Promise<boolean> {
  cachedAnswer ??= invoke<boolean>("first_run_skipped")
    .then((skipped) => skipped === true)
    .catch(() => false);
  return cachedAnswer;
}

/** Forgets the cached cachedAnswer so a test can change it. */
export function resetFirstRunSkippedForTests(): void {
  cachedAnswer = null;
}
