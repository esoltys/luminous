<!--
  @component
  A radio station in a grid: its favicon (or a broadcast placeholder), name, codec and bitrate, with a play/pause button over the art. `playing` marks the station that is on.
-->
<script lang="ts">
  import {
    BroadcastIcon as Broadcast,
    PlayIcon as Play,
    PauseIcon as Pause,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import RadioStationContextMenu from "./RadioStationContextMenu.svelte";
  import CardShell from "../CardShell.svelte";
  import { customCoversStore } from "../../stores/customCovers.svelte";
  import { radioStationCoverTarget } from "../../utils/coverTargets";
  import { i18n } from "../../stores/i18n.svelte";
  import { resolveArtUrl, type RadioDirectoryStation } from "../../types";
  import { PLAIN_TILE_COVER, PLAIN_TILE_RING, useCardAppearance } from "../../utils/cardAppearance";
  import { isArtTooLowResolution } from "../../utils/covers";
  import { isStationOffline, stationActionLabel } from "../../utils/radioColumns";

  const plain = useCardAppearance() === "plain";

  let {
    station,
    playing = false,
    compact = false,
    onPlay,
  }: {
    station: RadioDirectoryStation;
    playing?: boolean;
    /** Renders a denser tile with no play/pause overlay and only the station name. */
    compact?: boolean;
    onPlay: (station: RadioDirectoryStation) => void;
  } = $props();

  let artFailed = $state(false);
  let menu = $state<{ x: number; y: number } | null>(null);
  const customArtUrl = $derived(
    customCoversStore.urlFor({ kind: "radio_station", uuid: station.stationuuid }),
  );
  // A cover the user chose beats the station's favicon (#2748).
  const artworkUrl = $derived(customArtUrl ?? resolveArtUrl(station.favicon));
  const formatLabel = $derived(
    [station.codec?.trim(), station.bitrate > 0 ? `${station.bitrate} kbps` : ""]
      .filter(Boolean)
      .join(" "),
  );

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

<CardShell
  data-testid="radio-station-card"
  data-station-uuid={station.stationuuid}
  label={actionLabel}
  title={offlineTooltip}
  disabled={!station.playable}
  onclick={() => onPlay(station)}
  coverTarget={radioStationCoverTarget(station.stationuuid, station.name)}
  oncontextmenu={(e) => {
    // Stop here so a wrapper that has its own menu (Home's pinned row) doesn't open a second one.
    e.preventDefault();
    e.stopPropagation();
    menu = { x: e.clientX, y: e.clientY };
  }}
  class="w-full flex flex-col select-none {isOffline ? 'opacity-50' : ''} {plain
    ? ''
    : 'bg-brand-sidebar border border-brand-border/60 rounded-b-xl overflow-hidden'}"
>
  <div
    class="aspect-square bg-brand-main flex items-center justify-center text-brand-accent-text relative overflow-hidden w-full {plain
      ? PLAIN_TILE_COVER
      : ''} {station.playable ? '' : 'opacity-60'}"
  >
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
        class="w-full h-full object-contain transition-transform duration-300 group-hover:scale-105"
      />
    {:else}
      <Broadcast class="w-12 h-12 text-brand-text-secondary" />
    {/if}

    {#if station.playable && !compact}
      <span
        class="absolute inset-0 flex items-center justify-center bg-brand-sidebar/65 text-brand-text-primary transition-opacity duration-150 {playing
          ? 'opacity-100'
          : 'opacity-0 group-hover:opacity-100 group-has-[:focus-visible]:opacity-100'}"
      >
        <span
          class="w-11 h-11 rounded-full bg-brand-accent text-brand-accent-contrast flex items-center justify-center shadow-lg"
        >
          {#if playing}
            <Pause class="w-5 h-5" weight="fill" />
          {:else}
            <Play class="w-5 h-5" weight="fill" />
          {/if}
        </span>
      </span>
    {/if}

    {#if plain}
      <div class={PLAIN_TILE_RING}></div>
    {/if}
  </div>

  <div
    class="flex flex-col flex-1 {plain ? (compact ? 'pt-2' : 'pt-3') : compact ? 'p-2.5' : 'p-3.5'}"
  >
    <div class="flex items-center gap-1.5 min-w-0">
      {#if isOffline}
        <span title={offlineTooltip} role="img" aria-label={offlineTooltip}>
          <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-brand-text-primary" />
        </span>
      {/if}
      <p
        dir="auto"
        class="font-semibold {compact
          ? 'text-xs'
          : 'text-sm'} text-brand-text-primary group-hover:text-brand-accent-text transition-colors duration-150 truncate text-start min-w-0 {isOffline
          ? 'line-through'
          : ''}"
      >
        {station.name || i18n.t("radio.unnamedStation")}
      </p>
    </div>

    {#if !compact && formatLabel}
      <p class="mt-0.5 text-xs text-brand-text-secondary font-medium truncate">
        {formatLabel}
      </p>
    {/if}
  </div>

  {#if !plain}
    <div
      class="absolute inset-0 rounded-b-xl ring-2 ring-inset ring-transparent group-hover:ring-brand-accent transition-[box-shadow] duration-200 pointer-events-none"
    ></div>
  {/if}
</CardShell>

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
