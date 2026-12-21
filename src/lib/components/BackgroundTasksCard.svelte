<!--
  @component
  Settings → Sources: single grouped card showing active background file-reading tasks
  (loudness analysis, tempo/key detection, sync key audio hashing) with a shared explanation,
  per-task progress bars, and deep links straight to each task's toggle.
-->
<script lang="ts">
  import { PulseIcon as Activity, ArrowRightIcon as ArrowRight } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { loudnessStore } from "../stores/loudness.svelte";
  import { musicalAnalysisStore } from "../stores/musicalAnalysis.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { onedriveStore } from "../stores/onedrive.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { syncKeyHashStore } from "../stores/syncKeyHash.svelte";
  import { formatNumber } from "../utils/formatters";
  import LinkButton from "./LinkButton.svelte";

  interface TaskRow {
    id: string;
    label: string;
    detail?: string;
    remaining: number;
    total: number;
    /** Songs the task could not read; shown instead of progress once nothing remains. */
    unreadable?: number;
    linkLabel: string;
    onNavigate: () => void;
  }

  let { tasks: tasksOverride }: { tasks?: TaskRow[] } = $props();

  const storeTasks = $derived.by(() => {
    const tasks: TaskRow[] = [];
    if (loudnessStore.enabled && loudnessStore.analysisRemaining > 0) {
      tasks.push({
        id: "loudness",
        label: i18n.t("settings.backgroundTaskLoudnessLabel"),
        remaining: loudnessStore.analysisRemaining,
        total: loudnessStore.analysisTotal,
        linkLabel: i18n.t("settings.backgroundTaskOpenEqualizer"),
        onNavigate: () => navigationStore.openSettings("equalizer", "loudness"),
      });
    }
    if (prefs.detectTempoAndKey && musicalAnalysisStore.remaining > 0) {
      tasks.push({
        id: "tempo-key",
        label: i18n.t("settings.backgroundTaskTempoKeyLabel"),
        detail: i18n.t("settings.backgroundTaskTempoKeyDetail"),
        remaining: musicalAnalysisStore.remaining,
        total: musicalAnalysisStore.total,
        linkLabel: i18n.t("settings.backgroundTaskOpenGeneral"),
        onNavigate: () => navigationStore.openSettings("general", "detect-tempo-key"),
      });
    }
    if (
      prefs.backgroundSyncKeyHashing &&
      (syncKeyHashStore.remaining > 0 || syncKeyHashStore.unreadable > 0)
    ) {
      tasks.push({
        id: "sync-key",
        label: i18n.t("settings.backgroundTaskSyncKeyLabel"),
        detail: i18n.t("settings.backgroundTaskSyncKeyDetail"),
        remaining: syncKeyHashStore.remaining,
        total: syncKeyHashStore.total,
        unreadable: syncKeyHashStore.unreadable,
        linkLabel: i18n.t("settings.backgroundTaskOpenScanning"),
        onNavigate: () => navigationStore.openSettings("sources", "background-sync-key"),
      });
    }
    return tasks;
  });

  const activeTasks = $derived(tasksOverride ?? storeTasks);
</script>

{#if activeTasks.length > 0}
  <section
    aria-label={i18n.t("settings.backgroundTasksTitle")}
    class="bg-brand-main/60 border border-brand-accent/30 rounded-xl p-4 space-y-3"
  >
    <div class="space-y-1">
      <div class="flex items-center gap-2">
        <Activity class="w-4 h-4 text-brand-accent-text shrink-0" />
        <h3 class="text-xs font-semibold text-brand-text-primary">
          {i18n.t("settings.backgroundTasksTitle")}
        </h3>
      </div>
      <p class="text-xs text-brand-text-secondary leading-relaxed">
        {i18n.t("settings.backgroundTasksHint")}
      </p>
      {#if onedriveStore.syncEnabled && syncKeyHashStore.remaining > 0}
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("settings.backgroundTaskSyncWaitNote")}
        </p>
      {/if}
    </div>

    <div class="space-y-3">
      {#each activeTasks as task (task.id)}
        {const safeTotal = $derived(Math.max(task.total, task.remaining))}
        {const completed = $derived(safeTotal - task.remaining)}
        {const percent = $derived(safeTotal > 0 ? Math.floor((completed / safeTotal) * 100) : 0)}
        {const unreadable = $derived(task.unreadable ?? 0)}
        <div class="bg-brand-main border border-brand-border/60 rounded-lg p-3 space-y-2">
          <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
            <div class="min-w-0 flex flex-wrap items-baseline gap-x-2">
              <span class="text-xs font-medium text-brand-text-primary">{task.label}</span>
              {#if task.detail}
                <span class="text-xs text-brand-text-secondary">{task.detail}</span>
              {/if}
            </div>
            <LinkButton
              onclick={task.onNavigate}
              tone="accent"
              inline
              iconPosition="end"
              class="text-xs font-medium shrink-0"
            >
              {task.linkLabel}
              {#snippet icon()}
                <ArrowRight class="w-3.5 h-3.5" />
              {/snippet}
            </LinkButton>
          </div>

          {#if task.remaining > 0}
            <div
              role="progressbar"
              aria-label={task.label}
              aria-valuenow={completed}
              aria-valuemin={0}
              aria-valuemax={safeTotal}
              class="w-full bg-brand-sidebar rounded-full h-1.5 overflow-hidden border border-brand-border/40"
            >
              <div
                class="bg-brand-accent h-1.5 rounded-full transition-all duration-300"
                style="width: {percent}%"
              ></div>
            </div>

            <div class="flex justify-between items-center text-xs text-brand-text-secondary">
              <span>
                {i18n.t("settings.backgroundTaskProgress", {
                  completed: formatNumber(completed),
                  total: formatNumber(safeTotal),
                  percent: String(percent),
                })}
              </span>
              <span>
                {i18n.plural("settings.backgroundTaskRemaining", task.remaining, {
                  count: formatNumber(task.remaining),
                })}
              </span>
            </div>
          {/if}
          {#if unreadable > 0}
            <p class="text-xs text-brand-text-secondary">
              {i18n.plural("settings.backgroundTaskUnreadable", unreadable, {
                count: formatNumber(unreadable),
              })}
            </p>
          {/if}
        </div>
      {/each}
    </div>
  </section>
{/if}
