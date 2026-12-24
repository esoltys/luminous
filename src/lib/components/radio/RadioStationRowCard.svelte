<!--
  @component
  The compact (row) form of RadioStationCard, used when a view's card appearance is set to rows, with the station's country and tags under its name.
-->
<script lang="ts">
  import {
    PlayIcon as Play,
    PauseIcon as Pause,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { resolveArtUrl, type RadioDirectoryStation } from "../../types";
  import { radioCountryName } from "../../utils/radioNames";
  import { isArtTooLowResolution } from "../../utils/covers";
  import { isStationOffline, stationActionLabel } from "../../utils/radioColumns";
  import RadioStationContextMenu from "./RadioStationContextMenu.svelte";
  import GeneratedCover from "../GeneratedCover.svelte";
  import RowCard from "../RowCard.svelte";

  let {
    station,
    playing = false,
    onPlay,
    prefix,
    note,
  }: {
    station: RadioDirectoryStation;
    playing?: boolean;
    onPlay: (station: RadioDirectoryStation) => void;
    /** Leads the row (e.g. a chart rank), like AlbumRowCard's `prefix`. */
    prefix?: import("svelte").Snippet;
    /** Follows the bitrate on the title line, like AlbumRowCard's `yearNote`. */
    note?: import("svelte").Snippet;
  } = $props();

  /** The second line, where an album row names its artist. */
  const subtitle = $derived(
    [
      radioCountryName(station.countrycode, station.country, i18n.currentLocale),
      ...(station.tags ?? "")
        .split(/[,;]/)
        .map((t) => t.trim())
        .filter(Boolean)
        .slice(0, 2),
    ]
      .filter(Boolean)
      .join(" · "),
  );

  let artFailed = $state(false);
  let menu = $state<{ x: number; y: number } | null>(null);
  const artworkUrl = $derived(resolveArtUrl(station.favicon));
  const isOffline = $derived(isStationOffline(station));
  const offlineTooltip = $derived(
    isOffline ? i18n.t("radio.stationOfflineRetryTooltip") : undefined,
  );
  const actionLabel = $derived(
    stationActionLabel(
      station,
      playing,
      offlineTooltip ?? "",
      i18n.t("radio.playingLabel", { name: station.name }),
      i18n.t("radio.playStation", { name: station.name }),
    ),
  );

  $effect(() => {
    void station.favicon;
    artFailed = false;
  });
</script>

<RowCard
  data-testid="radio-station-row-card"
  data-station-uuid={station.stationuuid}
  label={actionLabel}
  title={offlineTooltip}
  disabled={!station.playable}
  onclick={() => onPlay(station)}
  oncontextmenu={(e) => {
    e.preventDefault();
    e.stopPropagation();
    menu = { x: e.clientX, y: e.clientY };
  }}
  {prefix}
  leadingClass="w-11 h-11 bg-brand-main border border-brand-border/60 flex items-center justify-center"
  bodyClass="flex flex-col gap-0.5"
  class={!station.playable ? "opacity-60" : isOffline ? "opacity-50" : ""}
>
  {#snippet leading()}
    {#if artworkUrl && !artFailed}
      <img
        src={artworkUrl}
        alt=""
        loading="lazy"
        onload={(e) => {
          if (isArtTooLowResolution(e.currentTarget as HTMLImageElement)) artFailed = true;
        }}
        onerror={() => {
          artFailed = true;
        }}
        class="w-full h-full object-contain"
      />
    {:else}
      <GeneratedCover seed={station.stationuuid} radio />
    {/if}

    {#if station.playable}
      <span
        class="absolute inset-0 flex items-center justify-center bg-brand-sidebar/70 text-brand-text-primary transition-opacity duration-150 {playing
          ? 'opacity-100'
          : 'opacity-0 group-hover:opacity-100 group-has-[:focus-visible]:opacity-100'}"
      >
        {#if playing}
          <Pause class="w-4 h-4" weight="fill" />
        {:else}
          <Play class="w-4 h-4" weight="fill" />
        {/if}
      </span>
    {/if}
  {/snippet}

  <div class="flex items-center justify-between gap-2 min-w-0">
    <div class="flex items-center gap-1.5 min-w-0">
      {#if isOffline}
        <span title={offlineTooltip} role="img" aria-label={offlineTooltip}>
          <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-brand-text-primary" />
        </span>
      {/if}
      <p
        class="truncate text-sm font-semibold text-brand-text-primary group-hover:text-brand-accent-text transition-colors min-w-0 {isOffline
          ? 'line-through'
          : ''}"
      >
        {station.name || i18n.t("radio.unnamedStation")}
      </p>
    </div>
    {#if station.bitrate > 0 || note}
      <span class="flex items-center gap-2 shrink-0">
        {#if station.bitrate > 0}
          <span class="text-xs text-brand-text-secondary font-medium tabular-nums">
            {station.bitrate} kbps
          </span>
        {/if}
        {@render note?.()}
      </span>
    {/if}
  </div>
  <!-- Non-breaking space keeps rows one height when a station has neither. -->
  <p class="truncate text-xs text-brand-text-secondary font-medium min-w-0">
    {subtitle || "\u00a0"}
  </p>
</RowCard>

{#if menu}
  <RadioStationContextMenu
    x={menu.x}
    y={menu.y}
    {station}
    onClose={() => {
      menu = null;
    }}
  />
{/if}
