<!--
  @component
  A playlist in a grid, with a stack of its album covers in a frame tinted for its kind (custom, smart, queue and so on). A badge shows when it is linked to a playlist file, and a warning when that file is in conflict.
-->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import {
    BroadcastIcon as Radio,
    SparkleIcon as Sparkles,
    FileAudioIcon,
    WarningIcon,
  } from "phosphor-svelte";
  import CardBadge from "./CardBadge.svelte";
  import type { Playlist, PlaylistItem } from "../types";
  import { songsToCoverStack } from "../utils/covers";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { formatRelativeDate } from "../utils/date";
  import CoverStack from "./CoverStack.svelte";
  import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import PlaylistCardShell from "./PlaylistCardShell.svelte";
  import PlaylistCoverFrame from "./PlaylistCoverFrame.svelte";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";

  import {
    formatPlaylistItemCount,
    getPlaylistCapabilities,
    getPlaylistDisplayName,
    getPlaylistKindAndSubtitle,
  } from "../utils/playlist";

  let {
    playlist,
    onclick,
    widthClass = "w-full",
    oncontextmenu,
  }: {
    playlist: Playlist;
    onclick: () => void;
    widthClass?: string;
    oncontextmenu?: (e: MouseEvent) => void;
  } = $props();

  const smartTheme = getPlaylistCardTheme("smart");
  const fileTheme = getPlaylistCardTheme("file");

  let cardTitle = $derived(getPlaylistDisplayName(playlist));

  let tracks = $state<PlaylistItem[]>([]);

  $effect(() => {
    const id = playlist.id;
    invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId: id })
      .then((res) => {
        if (playlist.id === id) {
          tracks = res;
        }
      })
      .catch((err) => {
        console.error("Failed to load playlist tracks for card:", err);
      });
  });

  // Request a larger pool than CoverStack's 6 visible tiles so rejected low-res
  // or broken covers can skip forward to sharper candidates.
  let topAlbums = $derived(
    songsToCoverStack(
      tracks.filter((t) => !!t.song).map((t) => t.song!),
      18,
    ),
  );

  let presentation = $derived(getPlaylistKindAndSubtitle(playlist));
  let themeKind = $derived(presentation.kind);
  let subtitleLabel = $derived(presentation.subtitle);

  let coverTarget = $derived(playlistCoverTarget(playlist.id, cardTitle));
  let customCoverUrl = $derived(customCoversStore.urlFor(coverTarget.target));

  let isActive = $derived(playlistsStore.effectivePinnedPlaylistId === playlist.id);

  let updatedLabel = $derived(formatRelativeDate(playlist.updated));
</script>

{#snippet cover()}
  <!-- Every playlist sits in its kind's tinted frame (user-made ones use `manual`). The Queue
       always shows its icon rather than cover art. -->
  {#if customCoverUrl}
    <img
      src={customCoverUrl}
      alt=""
      loading="lazy"
      class="w-full h-full object-cover rounded-[inherit]"
    />
  {:else if prefs.cardCoverStyle === "dynamic"}
    <PlaylistTemplateCover
      kind={themeKind}
      title={cardTitle}
      seed={String(playlist.id)}
      hoverEffect
    />
  {:else}
    <PlaylistCoverFrame gradientClass={getPlaylistCardTheme(themeKind).gradientClass}>
      {#if topAlbums.length > 0 && themeKind !== "queue"}
        <CoverStack covers={topAlbums} hoverEffect sizeClass="w-[82%] h-[82%]">
          {#snippet fallback()}
            <PlaylistKindIcon kind={themeKind} sizeClass="w-10 h-10" />
          {/snippet}
        </CoverStack>
      {:else}
        <PlaylistKindIcon kind={themeKind} sizeClass="w-10 h-10" />
      {/if}
    </PlaylistCoverFrame>
  {/if}

  {#if themeKind === "smart"}
    <CardBadge
      icon={Sparkles}
      label={i18n.t("playlists.smartBadgeLabel")}
      title={i18n.t("playlists.smartRuleBasedTooltip")}
      colorClass={smartTheme.badgeColorClass}
    />
  {:else if playlist.source_path}
    <CardBadge
      icon={playlist.source_conflict ? WarningIcon : FileAudioIcon}
      label={i18n.t("playlists.fileBadgeLabel")}
      title={playlist.source_conflict
        ? i18n.t("playlists.fileConflictBadgeTooltip", { path: playlist.source_path })
        : i18n.t("playlists.fileBadgeTooltip", { path: playlist.source_path })}
      colorClass={fileTheme.badgeColorClass}
    />
  {/if}
{/snippet}

{#snippet footer()}
  {#if getPlaylistCapabilities(playlist).canMakeActive}
    {#if !isActive}
      <button
        onclick={(e) => {
          e.stopPropagation();
          playlistsStore.pinPlaylist(playlist.id);
        }}
        class="relative z-10 mt-2.5 w-full py-1 px-2.5 text-xs font-semibold rounded-lg bg-brand-main/80 hover:bg-brand-accent hover:text-brand-accent-contrast border border-brand-border/60 text-brand-text-secondary hover:border-transparent transition-colors duration-150 flex items-center justify-center gap-1.5 shadow-xs"
        title={i18n.t("playlists.makeActiveBtn")}
      >
        <Radio class="w-3.5 h-3.5 text-brand-accent-text group-hover:text-current" />
        <span>{i18n.t("playlists.makeActiveBtn")}</span>
      </button>
    {:else}
      <div
        class="mt-2.5 w-full py-1 px-2.5 text-xs font-semibold rounded-lg bg-brand-accent/15 text-brand-accent-text border border-brand-accent/30 flex items-center justify-center gap-1.5 select-none"
      >
        <Radio class="w-3.5 h-3.5 text-brand-accent-text animate-pulse" />
        <span>{i18n.t("playlists.activeBadgeLabel")}</span>
      </div>
    {/if}
  {/if}
{/snippet}

<PlaylistCardShell
  {widthClass}
  {onclick}
  {oncontextmenu}
  {coverTarget}
  title={cardTitle}
  {subtitleLabel}
  {updatedLabel}
  trackCount={playlist.track_count}
  countLabel={formatPlaylistItemCount(playlist, playlist.track_count)}
  {cover}
  {footer}
/>
