<script lang="ts">
  import { onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { ShieldWarningIcon as ShieldWarning } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { createEventScope } from "../utils/eventScope";
  import { describeIntegrityIssue } from "../utils/integrityReason";
  import { isLocalSong, type Song, type SongIntegrityIssue } from "../types";

  /**
   * Info sidebar row for audio integrity: surfaces any fresh `'warning'` or
   * `'corrupt'` record for the active local track below Provenance, and
   * renders nothing when there is no issue to report.
   */
  interface Props {
    song: Song;
  }

  let { song }: Props = $props();

  let eligible = $derived(isLocalSong(song));
  let issue = $state<SongIntegrityIssue | null>(null);
  let copy = $derived(
    issue ? describeIntegrityIssue(issue.error_detail, issue.status === "warning") : null,
  );

  const events = createEventScope(import.meta.hot);

  async function refresh(songId: number) {
    if (!eligible || !songId) {
      issue = null;
      return;
    }
    try {
      const result = await invoke<SongIntegrityIssue | null>("get_song_integrity", {
        songId,
      });
      if (song.id === songId) {
        issue = result;
      }
    } catch {
      if (song.id === songId) {
        issue = null;
      }
    }
  }

  $effect(() => {
    const id = song.id;
    issue = null;
    if (eligible && id) {
      void refresh(id);
    }
  });

  void events.listen("song-integrity-changed", () => {
    if (eligible && song.id) {
      void refresh(song.id);
    }
  });

  onDestroy(() => {
    events.dispose();
  });
</script>

{#if eligible && issue && copy}
  <div class="space-y-1 text-xs" data-testid="integrity-row">
    <div class="flex items-start justify-between gap-3">
      <span class="text-brand-text-secondary shrink-0">
        {i18n.t("playerBar.audioIntegrityLabel", {}, "Audio integrity")}
      </span>
      <div class="flex items-center gap-1.5 flex-wrap justify-end min-w-0 text-end">
        <span
          class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[11px] font-medium chip-neutral"
          data-testid="integrity-status"
        >
          <ShieldWarning class="w-3 h-3 shrink-0" aria-hidden="true" />
          {copy.label}
        </span>
      </div>
    </div>
    {#if copy.description}
      <p class="text-brand-text-secondary text-start" data-testid="integrity-detail">
        {copy.description}
      </p>
    {/if}
  </div>
{/if}
