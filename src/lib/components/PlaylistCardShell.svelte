<script lang="ts">
  import type { Snippet } from "svelte";
  import CardShell from "./CardShell.svelte";
  import type { LabelledCoverTarget } from "../types/coverTarget";
  import { i18n } from "../stores/i18n.svelte";
  import { PLAIN_TILE_COVER, useCardAppearance } from "../utils/cardAppearance";

  let {
    widthClass = "w-full",
    onclick,
    oncontextmenu,
    coverTarget,
    title,
    subtitleLabel = null,
    updatedLabel,
    trackCount,
    countLabel,
    cover,
    footer,
    compact = false,
  }: {
    widthClass?: string;
    onclick: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    /** Makes the card accept a dropped image as its cover art (#2748). */
    coverTarget?: LabelledCoverTarget;
    title: string;
    subtitleLabel?: string | null;
    updatedLabel: string;
    trackCount: number;
    countLabel?: string;
    cover: Snippet;
    footer?: Snippet;
    /** Renders a denser tile showing only the title below the cover. Callers passing
     * `PlaylistTemplateCover` in `cover` should also pass `showGlyph={!compact}`. */
    compact?: boolean;
  } = $props();

  const plain = useCardAppearance() === "plain";
  const resolvedCountLabel = $derived(
    countLabel ?? i18n.plural("playlists.songsCount", trackCount),
  );

  // Plain tiles fold the kind and the song count onto one line ("Moment mix, 299 songs").
  const plainDetail = $derived([subtitleLabel, resolvedCountLabel].filter(Boolean).join(", "));
</script>

<CardShell
  label={[title, subtitleLabel].filter(Boolean).join(", ")}
  {onclick}
  {oncontextmenu}
  {coverTarget}
  class="{widthClass} h-full flex flex-col text-start {plain
    ? ''
    : `bg-brand-sidebar border border-brand-border/60 rounded-xl ${compact ? 'p-2.5' : 'p-4'} outline-2 -outline-offset-2 outline-transparent hover:outline-brand-accent transition-[outline-color,border-color] duration-200`}"
>
  <div
    class="aspect-square w-full {compact
      ? 'mb-2'
      : 'mb-3'} bg-brand-main relative flex items-center justify-center overflow-hidden {plain
      ? PLAIN_TILE_COVER
      : ''}"
  >
    {@render cover()}
  </div>

  <p
    dir="auto"
    class="font-semibold {compact
      ? 'text-xs'
      : 'text-sm'} text-brand-text-primary group-hover:text-brand-accent-text group-hover:underline transition-colors duration-150 text-start truncate w-full"
    {title}
  >
    {title}
  </p>
  {#if !compact}
    {#if plain}
      <div class="text-xs text-brand-text-secondary truncate w-full mt-0.5 font-medium">
        {plainDetail}
      </div>
    {:else}
      {#if subtitleLabel}
        <div class="text-xs text-brand-text-secondary truncate w-full mt-0.5 font-medium">
          {subtitleLabel}
        </div>
      {/if}
      <div
        class="flex items-center justify-between mt-1.5 text-xs leading-[22px] text-brand-text-secondary"
      >
        <span class="truncate">{updatedLabel}</span>
        <span class="shrink-0">{resolvedCountLabel}</span>
      </div>
    {/if}

    {#if footer}
      {@render footer()}
    {/if}
  {/if}
</CardShell>
