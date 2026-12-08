<!--
  @component
  Shared row shell for playlists, auto-playlists, and mixes, mirroring PlaylistCardShell
  for compact row mode on top of RowCard.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import RowCard from "./RowCard.svelte";
  import { i18n } from "../stores/i18n.svelte";

  interface Props {
    onClick: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    onContextMenu?: (e: MouseEvent) => void;
    title: string;
    subtitleLabel?: string | null;
    updatedLabel?: string | null;
    trackCount: number;
    countLabel?: string;
    /** Border and background tint classes for the 44px leading icon/cover box. */
    tintClass?: string;
    cover: Snippet;
  }

  let {
    onClick,
    oncontextmenu,
    onContextMenu,
    title,
    subtitleLabel = null,
    updatedLabel = null,
    trackCount,
    countLabel,
    tintClass = "",
    cover,
  }: Props = $props();

  const resolvedCountLabel = $derived(
    countLabel ?? i18n.plural("playlists.songsCount", trackCount),
  );
</script>

<RowCard
  label={[title, subtitleLabel].filter(Boolean).join(", ")}
  onclick={() => onClick()}
  oncontextmenu={(e) => {
    (oncontextmenu || onContextMenu)?.(e);
  }}
  leadingClass="w-11 h-11 flex items-center justify-center border {tintClass}"
>
  {#snippet leading()}
    {@render cover()}
  {/snippet}

  <p class="truncate text-sm font-semibold text-brand-text-primary" {title}>
    {title}
  </p>
  {#if subtitleLabel}
    <p class="truncate text-xs text-brand-text-secondary font-medium" title={subtitleLabel}>
      {subtitleLabel}
    </p>
  {/if}

  {#snippet trailing()}
    <div class="max-w-40 text-end">
      <p class="text-xs text-brand-text-secondary font-medium tabular-nums truncate">
        {resolvedCountLabel}
      </p>
      {#if updatedLabel}
        <p class="text-xs text-brand-text-secondary truncate">{updatedLabel}</p>
      {/if}
    </div>
  {/snippet}
</RowCard>
