<script lang="ts">
  import { focusAndSelect } from "../utils/focusAndSelect";
  import { fade } from "../utils/motion";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import {
    PlayIcon as Play,
    PencilSimpleIcon as Pencil,
    CheckIcon as Check,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    ShareNetworkIcon as Share,
    InfinityIcon as Infinity,
  } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import MoreIcon from "./MoreIcon.svelte";
  import { isLiveSong } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { showError } from "../utils/actionError";
  import type { Playlist, QueuePopulationMode } from "../types";
  import {
    formatPlaylistItemCount,
    type PlaylistCapabilities,
    getPlaylistKindAndSubtitle,
  } from "../utils/playlist";
  import { formatUpdatedAgo, radioStore } from "../stores/radio.svelte";
  import { songsToCoverStack, songCoverSeed } from "../utils/covers";
  import CoverArt from "./CoverArt.svelte";
  import CoverMosaic from "./CoverMosaic.svelte";
  import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import Button from "./Button.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import IconActionButton from "./IconActionButton.svelte";
  import { formatHoursMinutes } from "../utils/formatters";
  import Tabs from "./Tabs.svelte";

  import { populationModeTabProps } from "../populationModes";

  interface Props {
    playlist: Playlist;
    capabilities: PlaylistCapabilities;
    displayTitle: string;
    /** How the playlist fits its size limit, when it has one. */
    sizeStatus: string | null | undefined;
    /** The "more actions" button, which the overflow menu and size popover hang from. */
    overflowButtonEl?: HTMLButtonElement;
    onPlayAll: () => void;
    onSaveQueue: () => void;
    onShare: () => void;
    onToggleOverflow: () => void;
  }

  let {
    playlist,
    capabilities,
    displayTitle,
    sizeStatus,
    overflowButtonEl = $bindable(),
    onPlayAll,
    onSaveQueue,
    onShare,
    onToggleOverflow,
  }: Props = $props();

  const CustomPlaylistIcon = getPlaylistCardTheme("manual").icon;

  let tracks = $derived(playlistsStore.activePlaylistTracks);
  let queueSong = $derived(playerStore.currentSong);
  let isEditingTitle = $state(false);
  let editTitleValue = $state("");
  let isChangingMode = $state(false);

  function startRename() {
    if (capabilities.renamable) {
      editTitleValue = playlist.name;
      isEditingTitle = true;
    }
  }

  async function saveRename() {
    if (!isEditingTitle) return;
    if (editTitleValue.trim() !== "" && editTitleValue.trim() !== playlist.name) {
      try {
        await playlistsStore.renamePlaylist(playlist.id, editTitleValue.trim());
      } catch (err) {
        showError(i18n.t("actionErrors.renamePlaylist"), err);
        return;
      }
    }
    isEditingTitle = false;
  }

  function cancelRename() {
    isEditingTitle = false;
  }

  let stationListUpdatedLabel = $derived(
    capabilities.showsStationUpdated
      ? formatUpdatedAgo(radioStore.status?.lastSyncedAt ?? null)
      : "",
  );

  let themeKind = $derived(getPlaylistKindAndSubtitle(playlist).kind);
  let customCoverUrl = $derived(
    customCoversStore.urlFor(playlistCoverTarget(playlist.id, displayTitle).target),
  );

  // Sample up to 24 covers (beyond HEADER_MOSAIC_COVERS) so failed remote
  // station logos can fall back to the next working logo without placeholders.
  let topAlbums = $derived(
    songsToCoverStack(
      tracks.filter((t) => !!t.song).map((t) => t.song!),
      24,
    ),
  );

  let allLiveStreams = $derived(
    tracks.length > 0 && tracks.every((item) => !!item.song && isLiveSong(item.song)),
  );

  let totalRuntimeLabel = $derived.by(() => {
    const totalNs = tracks.reduce((sum, item) => sum + (item.song?.length_nanosec ?? 0), 0);
    return formatHoursMinutes(Math.floor(totalNs / 1_000_000_000 / 60));
  });

  async function handleChangePopulationMode(mode: QueuePopulationMode) {
    if (mode === playlist.population_mode || isChangingMode) return;
    isChangingMode = true;
    try {
      await playlistsStore.setPlaylistPopulationMode(playlist.id, mode);
    } catch (err) {
      showError(i18n.t("actionErrors.changePopulationMode"), err);
    } finally {
      isChangingMode = false;
    }
  }
</script>

<div
  data-testid="playlist-header"
  class="relative z-30 w-full overflow-hidden border-b border-brand-border/60 acrylic-chrome-tint [--surface-tint:var(--color-brand-main)] px-6 {windowLayoutStore.isPinnedHeaderCollapsed
    ? 'py-3'
    : 'pt-6 pb-6'} shrink-0"
>
  <div class="flex items-start justify-between gap-6 relative z-10">
    <div class="flex flex-col justify-end gap-1.5 min-w-0 flex-1">
      {#if !windowLayoutStore.isPinnedHeaderCollapsed}
        {#if isEditingTitle}
          <div class="flex items-center gap-2">
            <input
              bind:value={editTitleValue}
              onkeydown={(e) => {
                if (e.key === "Enter") saveRename();
                else if (e.key === "Escape") cancelRename();
              }}
              class="bg-brand-sidebar border border-brand-accent text-brand-text-primary px-3 py-1 text-2xl font-bold rounded-lg focus:outline-none"
              {@attach focusAndSelect}
            />
            <IconActionButton
              variant="ghost"
              size="md"
              onclick={saveRename}
              class="text-brand-accent-text hover:text-brand-accent-text"
              title={i18n.t("playlists.saveRenameTooltip")}
            >
              {#snippet icon()}<Check class="w-5 h-5" />{/snippet}
            </IconActionButton>
            <IconActionButton
              variant="ghost"
              size="md"
              onclick={cancelRename}
              title={i18n.t("playlists.cancel")}
            >
              {#snippet icon()}<X class="w-5 h-5" />{/snippet}
            </IconActionButton>
          </div>
        {:else}
          <div class="flex items-center gap-3 group/title">
            <h1
              dir="auto"
              ondblclick={capabilities.renamable ? startRename : undefined}
              class="text-3xl @xl:text-4xl font-heading font-bold text-brand-text-primary transition-colors truncate py-0.5 leading-snug {capabilities.renamable
                ? 'hover:text-brand-accent-text'
                : ''}"
              title={capabilities.renamable ? i18n.t("playlists.renamePlaylistTooltip") : undefined}
            >
              {displayTitle}
            </h1>
            {#if capabilities.renamable}
              <IconActionButton
                variant="ghost"
                size="sm"
                onclick={startRename}
                class="opacity-0 group-hover/title:opacity-100 transition-opacity"
                title={i18n.t("playlists.renamePlaylistTooltip")}
              >
                {#snippet icon()}<Pencil class="w-4 h-4" />{/snippet}
              </IconActionButton>
            {/if}
          </div>
        {/if}

        <div
          class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-brand-text-primary font-medium"
        >
          <span>
            {formatPlaylistItemCount(playlist, tracks.length)}
          </span>
          {#if !allLiveStreams}
            <span>•</span>
            <span>{totalRuntimeLabel}</span>
          {/if}
          {#if sizeStatus}
            <span>•</span>
            <span>{sizeStatus}</span>
          {/if}
        </div>
      {/if}

      <div
        class="flex flex-wrap items-center gap-3 {windowLayoutStore.isPinnedHeaderCollapsed
          ? ''
          : 'mt-3'}"
      >
        <Button onclick={onPlayAll} disabled={tracks.length === 0} variant="primary">
          <Play class="w-4 h-4 fill-current" />
          {i18n.t("artistDetail.playAll")}
        </Button>
        {#if capabilities.showsAutoContinue}
          <Button
            onclick={() => playerStore.setAutoContinue(!playerStore.autoContinue)}
            variant="secondary"
            pressed={playerStore.autoContinue}
            title={`${i18n.t("playlists.autoContinue")}: ${playerStore.autoContinue ? i18n.t("common.on") : i18n.t("common.off")}`}
            aria-label={i18n.t("playlists.autoContinue")}
            class="transition-all"
          >
            <Infinity class="w-4 h-4 shrink-0" />
            <span>{i18n.t("playlists.autoContinue")}</span>
            <span
              class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full p-0.5 transition-colors duration-200 ease-out {playerStore.autoContinue
                ? 'bg-brand-accent'
                : 'bg-white/20'}"
              aria-hidden="true"
            >
              <span
                class="pointer-events-none inline-block h-3 w-3 rounded-full bg-white shadow-xs transition-transform duration-200 ease-out {playerStore.autoContinue
                  ? 'translate-x-3 rtl:-translate-x-3'
                  : 'translate-x-0'}"
              ></span>
            </span>
          </Button>
        {/if}
        {#if capabilities.canSaveAsCustom}
          <IconActionButton
            onclick={onSaveQueue}
            disabled={tracks.length === 0}
            title={i18n.t("playlists.saveQueueAsPlaylist", {}, "Save as custom playlist")}
            class="shrink-0"
          >
            {#snippet icon()}<CustomPlaylistIcon class="w-4 h-4" />{/snippet}
          </IconActionButton>
        {/if}
        {#if capabilities.pinnableToHome}
          <IconActionButton
            onclick={() => pinnedStore.toggle("playlist", String(playlist.id))}
            title={pinnedStore.isPinned("playlist", String(playlist.id))
              ? i18n.t("playlists.contextMenuUnpinHome")
              : i18n.t("playlists.contextMenuPinHome")}
            class="shrink-0"
          >
            {#snippet icon()}
              {#if pinnedStore.isPinned("playlist", String(playlist.id))}
                <PinOff class="w-4 h-4" />
              {:else}
                <Pin class="w-4 h-4" />
              {/if}
            {/snippet}
          </IconActionButton>
        {/if}
        {#if capabilities.shareable}
          <IconActionButton
            onclick={onShare}
            title={i18n.t("shareModal.menuItem")}
            class="shrink-0"
          >
            {#snippet icon()}<Share class="w-4 h-4" />{/snippet}
          </IconActionButton>
        {/if}
        <IconActionButton
          bind:buttonEl={overflowButtonEl}
          onclick={onToggleOverflow}
          title={i18n.t("playlists.moreActionsTooltip")}
          class="shrink-0"
        >
          {#snippet icon()}<MoreIcon class="w-4 h-4" />{/snippet}
        </IconActionButton>
      </div>

      {#if capabilities.showsPopulationMode && !windowLayoutStore.isPinnedHeaderCollapsed}
        <div class="flex flex-wrap items-center gap-2.5 mt-2.5 select-none relative z-40">
          <Tabs
            {...populationModeTabProps()}
            value={playlist.population_mode ?? "all"}
            disabled={isChangingMode}
            onchange={handleChangePopulationMode}
          />
        </div>
      {:else if capabilities.showsStationUpdated && stationListUpdatedLabel && !windowLayoutStore.isPinnedHeaderCollapsed}
        <div
          class="text-xs text-brand-text-secondary mt-2"
          data-testid="station-list-detail-updated"
        >
          {stationListUpdatedLabel}
        </div>
      {/if}
    </div>

    {#if !windowLayoutStore.isPinnedHeaderCollapsed}
      {#if capabilities.artworkStyle === "queue"}
        <div
          class="w-40 h-40 hidden @xl:flex shrink-0 bg-brand-main bg-gradient-to-br from-brand-accent/25 to-brand-accent/15 items-center justify-center overflow-hidden border border-brand-accent/30"
        >
          {#key playerStore.currentSong?.id}
            <div class="w-full h-full" in:fade={{ duration: 200 }}>
              {#if queueSong}
                <!-- Live stations have no embedded/folder/album art to query by songId. -->
                <CoverArt
                  songId={isLiveSong(queueSong) ? undefined : queueSong.id}
                  seed={songCoverSeed(queueSong)}
                  artEmbedded={queueSong.art_embedded}
                  artAutomatic={queueSong.art_automatic}
                  artManual={queueSong.art_manual}
                  sizeClass="w-full h-full"
                  contain={isLiveSong(queueSong)}
                />
              {:else}
                <div class="w-full h-full flex items-center justify-center">
                  <Layers class="w-16 h-16 text-brand-accent-text" />
                </div>
              {/if}
            </div>
          {/key}
        </div>
      {:else if customCoverUrl || capabilities.artworkStyle === "smart"}
        <div class="w-40 h-40 hidden @xl:flex shrink-0 overflow-hidden">
          <PlaylistTemplateCover
            kind={themeKind}
            seed={String(playlist.id ?? displayTitle)}
            covers={topAlbums}
            {customCoverUrl}
            variant="hero"
          />
        </div>
      {:else if topAlbums.length > 0}
        <div class="hidden @xl:flex items-center justify-end min-w-0 flex-1">
          <CoverMosaic covers={topAlbums} sizeClass="h-36" fit align="end" />
        </div>
      {/if}
    {/if}
  </div>
</div>
