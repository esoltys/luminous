import { BackgroundProgressStore } from "./backgroundProgress.svelte";

/** How many songs are still waiting for background tempo/key detection (#1943), so Settings can
 *  explain the disk activity. Fed by the initial progress plus "musical-analysis-progress" events. */
export const musicalAnalysisStore = new BackgroundProgressStore(
  "get_musical_analysis_progress",
  "musical-analysis-progress",
  "tempo/key analysis",
);
