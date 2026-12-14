<!--
  @component
  Renders a folder-template preset's path levels in words (folder hierarchy + file name)
  for people who do not read pattern syntax.
-->
<script lang="ts">
  import { FolderIcon as Folder, MusicNoteIcon as Music } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import type { TemplatePreset } from "../utils/organizePresets";

  let { preset }: { preset: TemplatePreset } = $props();
</script>

{#each preset.outline as row, depth (row.labelKey)}
  <span
    class="flex items-start gap-1.5 min-w-0 {row.optional
      ? 'text-brand-text-secondary italic'
      : 'text-brand-text-secondary'}"
    style:padding-inline-start="{depth * 0.75}rem"
  >
    {#if row.kind === "file"}
      <Music aria-hidden="true" class="w-3 h-3 mt-0.5 shrink-0 text-brand-text-secondary" />
    {:else}
      <Folder aria-hidden="true" class="w-3 h-3 mt-0.5 shrink-0 text-brand-accent-text/80" />
    {/if}
    <!-- The icons carry folder-vs-file visually; screen readers get it in words.
         Labels wrap rather than truncate: the deepest row is the narrowest. -->
    <span aria-hidden="true" class="min-w-0 break-words">{i18n.t(row.labelKey)}</span>
    <span class="sr-only">
      {i18n.t(row.kind === "file" ? "organizer.outlineFileSr" : "organizer.outlineFolderSr", {
        name: i18n.t(row.labelKey),
      })}
    </span>
  </span>
  <!-- Word break between rows in the accessible description. Rows are
       block-level (display: flex), so this whitespace is never painted. -->
  {" "}
{/each}
