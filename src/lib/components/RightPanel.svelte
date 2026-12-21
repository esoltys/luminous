<script lang="ts">
  import { playerStore } from "../stores/player.svelte";
  import { inspectorStore } from "../stores/inspector.svelte";
  import {
    MusicNotesIcon as Music,
    DiscIcon as Disc,
    MicrophoneStageIcon as Mic2,
    ArrowUUpLeftIcon as Return,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
  } from "phosphor-svelte";
  import { SIDEBAR_NAV_TEXT_CLASS } from "../utils/sidebarNav";
  import { i18n } from "../stores/i18n.svelte";
  import InfoSections from "./InfoSections.svelte";
  import ProvenanceRow from "./ProvenanceRow.svelte";
  import IntegrityRow from "./IntegrityRow.svelte";
  import { contextStore } from "../stores/context.svelte";

  interface Props {
    isOpen?: boolean;
    width?: number;
    /** Docked in the layout (true) or shown as a transient overlay (false). */
    pinned?: boolean;
    onTogglePin?: () => void;
  }

  let { isOpen = true, width = 288, pinned = true, onTogglePin }: Props = $props();

  // Names the action, not the state, so the label and glyph agree.
  let pinLabel = $derived(
    pinned
      ? i18n.t("topNav.unpinRightPanel", {}, "Unpin info sidebar")
      : i18n.t("topNav.pinRightPanel", {}, "Pin info sidebar"),
  );

  // What the panel describes: the selected song, the viewed album/artist, or the
  // playing song (see inspectorStore). "currentSong" below is that subject's song.
  let subject = $derived(inspectorStore.subject);
  let currentSong = $derived(subject?.song);
  let isPlayingSubject = $derived(subject?.source === "playing");
  // An album/artist has no single track, so track-level detail is omitted.
  let isEntitySubject = $derived(subject?.kind === "album" || subject?.kind === "artist");
  let headingLabel = $derived.by(() => {
    switch (subject?.kind === "song" ? subject.source : subject?.kind) {
      case "selection":
        return i18n.t("playerBar.selectedTrackHeading", {}, "Selected song");
      case "album":
        return i18n.t("playerBar.albumHeading", {}, "Album");
      case "artist":
        return i18n.t("playerBar.artistHeading", {}, "Artist");
      default:
        return i18n.t("playerBar.nowPlayingHeading", {}, "Now playing");
    }
  });

  let scrollContainer = $state<HTMLDivElement>();

  // Reset scroll position when the inspected subject changes so the new
  // content starts predictably at the top.
  $effect(() => {
    const _key = subject?.key;
    if (scrollContainer) {
      scrollContainer.scrollTop = 0;
    }
  });
  // Selection changes far more often than tracks do (arrowing through rows); the store debounces
  // its fetches.
  const info = contextStore.for(() => subject ?? null, {
    songEvents: () => true,
  });
</script>

{#snippet returnPill(onclick: () => void, label: string)}
  <button
    type="button"
    {onclick}
    class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full border border-brand-border bg-brand-text-primary/5 text-xs font-medium whitespace-nowrap text-brand-text-secondary hover:text-brand-text-primary hover:border-brand-accent/40 hover:bg-brand-text-primary/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent/50 transition-colors cursor-pointer"
  >
    <Return class="w-3 h-3 shrink-0" />
    <span>{label}</span>
  </button>
{/snippet}

<aside
  data-walkthrough-target="right-panel"
  style="width: {width}px;"
  class="relative flex flex-col h-full text-brand-text-secondary select-none flex-shrink-0 overflow-hidden"
>
  {#if onTogglePin}
    <button
      type="button"
      onclick={onTogglePin}
      aria-label={pinLabel}
      title={pinLabel}
      class="absolute top-1.5 start-0.5 z-10 p-1 rounded-md transition-colors {pinned
        ? 'text-brand-accent-text'
        : 'text-brand-text-secondary hover:text-brand-text-primary'} hover:bg-brand-text-primary/10"
    >
      <!-- The glyph names the action, like the label: a slashed pin to unpin, a pin to pin. -->
      {#if pinned}<PinOff size={14} />{:else}<Pin size={14} />{/if}
    </button>
  {/if}
  <!-- The floating PlayerBar dock (h-20 + bottom-4 inset = 96px = mb-24) overlays
       the bottom of the app on top of this panel — a bottom *margin* (rather than
       inner padding) actually shrinks this div's own box, so its scrollbar ends
       above the dock instead of running the full sidebar height behind it. -->
  <!-- pt-[22px] matches Sidebar's p-4 (16px) + navButton py-1.5 (6px) so the heading aligns with Home. -->
  <div
    bind:this={scrollContainer}
    class="flex-1 min-h-0 overflow-y-auto scroll-layer px-6 pt-[22px] pb-6 space-y-6 {currentSong
      ? 'mb-24'
      : ''}"
  >
    {#if currentSong}
      {const showViewedPill = $derived(Boolean(inspectorStore.otherViewedKind))}
      {const showPlayingPill = $derived(!isPlayingSubject && Boolean(playerStore.currentSong))}
      <div class="space-y-2.5">
        <h2
          class="flex items-center gap-3 {SIDEBAR_NAV_TEXT_CLASS} text-brand-text-primary min-w-0"
        >
          <div class="w-7 h-7 flex items-center justify-center shrink-0 text-brand-text-secondary">
            {#if subject?.kind === "album"}
              <Disc class="w-4 h-4" />
            {:else if subject?.kind === "artist"}
              <Mic2 class="w-4 h-4" />
            {:else}
              <Music class="w-4 h-4" />
            {/if}
          </div>
          <span class="truncate">{headingLabel}</span>
        </h2>
        <!-- The panel follows what you look at; the return arrow marks these as ways back to the viewed entity or what is playing, not titles. -->
        {#if showViewedPill || showPlayingPill}
          <div class="flex flex-wrap items-center gap-1.5">
            {#if showViewedPill}
              {@render returnPill(
                () => inspectorStore.showViewed(),
                inspectorStore.otherViewedKind === "album"
                  ? i18n.t("albumDetail.albumInfo", {}, "Album info")
                  : i18n.t("artistDetail.artistInfo", {}, "Artist info"),
              )}
            {/if}
            {#if showPlayingPill}
              {@render returnPill(
                () => inspectorStore.showPlaying(),
                i18n.t("playerBar.nowPlayingHeading", {}, "Now playing"),
              )}
            {/if}
          </div>
        {/if}
      </div>

      {#if isPlayingSubject && playerStore.stationNowPlaying}
        {const np = $derived(playerStore.stationNowPlaying)}
        <!-- The track the station announces right now (#2008). -->
        <div data-station-now-playing class="flex items-start justify-between gap-3 text-xs">
          <span class="text-brand-text-secondary shrink-0">
            {i18n.t("playerBar.onAirLabel", {}, "On air")}
          </span>
          <span class="text-brand-text-secondary text-end break-words min-w-0">
            {np.artist ? `${np.artist} — ${np.title}` : np.title}
          </span>
        </div>
      {/if}

      {#if !isEntitySubject}
        <ProvenanceRow song={currentSong} />
        <IntegrityRow song={currentSong} />
      {/if}

      <InfoSections view={info} isEntity={isEntitySubject} />
    {:else}
      <div class="flex flex-col items-center justify-center h-full text-center">
        <Music class="w-12 h-12 text-brand-text-secondary mb-3" />
        <p class="text-sm text-brand-text-secondary">{i18n.t("playerBar.notPlaying")}</p>
      </div>
    {/if}
  </div>
</aside>

<style>
  aside {
    scrollbar-width: thin;
    scrollbar-color: var(--color-border) transparent;
  }

  aside ::-webkit-scrollbar {
    width: 6px;
  }

  aside ::-webkit-scrollbar-track {
    background: transparent;
  }

  aside ::-webkit-scrollbar-thumb {
    background: var(--color-border);
    border-radius: 3px;
  }
</style>
