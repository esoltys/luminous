<!--
  @component
  A playlist in a grid, with a stack of its album covers in a frame tinted for its kind (custom, smart, queue and so on). The top-left glyph shows a file when it is linked to a playlist file, and a warning when that file is in conflict.
-->
<script lang="ts">
  import { displayPath } from "../stores/displayPath.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import {
    BroadcastIcon as Broadcast,
    RadioIcon,
    FileAudioIcon,
    WarningIcon,
  } from "phosphor-svelte";
  import type { Playlist, PlaylistItem } from "../types";
  import { songsToCoverStack } from "../utils/covers";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { formatRelativeDate } from "../utils/date";
  import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import PlaylistCardShell from "./PlaylistCardShell.svelte";

  import {
    formatPlaylistItemCount,
    getPlaylistCapabilities,
    getPlaylistDisplayName,
    getPlaylistKindAndSubtitle,
    isStationList,
  } from "../utils/playlist";

  let {
    playlist,
    onclick,
    widthClass = "w-full",
    oncontextmenu,
    showMakeActive = true,
    compact = false,
  }: {
    playlist: Playlist;
    onclick: () => void;
    widthClass?: string;
    oncontextmenu?: (e: MouseEvent) => void;
    /** Hosts that are not a browsing surface for playlists (the Home pins) turn the footer off. */
    showMakeActive?: boolean;
    /** Renders a denser tile with no corner glyph overlay and only the playlist title. */
    compact?: boolean;
  } = $props();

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

  // The top-left glyph replaces the kind's own when the playlist is file-backed (a conflict shows
  // a warning) or a radio station list (radio icon when custom, broadcast icon when smart).
  let corner = $derived.by(() => {
    if (playlist.source_path) {
      return playlist.source_conflict
        ? {
            glyph: WarningIcon,
            title: i18n.t("playlists.fileConflictTooltip", {
              path: displayPath(playlist.source_path),
            }),
          }
        : {
            glyph: FileAudioIcon,
            title: i18n.t("playlists.fileLinkedTooltip", {
              path: displayPath(playlist.source_path),
            }),
          };
    }
    if (isStationList(playlist)) {
      return { glyph: themeKind === "smart" ? Broadcast : RadioIcon };
    }
    return null;
  });

  let updatedLabel = $derived(formatRelativeDate(playlist.updated));
</script>

{#snippet cover()}
  <!-- Every playlist sits in its kind's tinted frame (user-made ones use `manual`). The Queue
       always shows its icon rather than cover art. -->
  <PlaylistTemplateCover
    kind={themeKind}
    seed={String(playlist.id)}
    covers={themeKind === "queue" ? [] : topAlbums}
    {customCoverUrl}
    hoverEffect
    glyph={corner?.glyph}
    glyphTitle={corner?.title}
    showGlyph={!compact}
  />
{/snippet}

{#snippet footer()}
  {#if showMakeActive && getPlaylistCapabilities(playlist).canMakeActive}
    {#if !isActive}
      <button
        onclick={(e) => {
          e.stopPropagation();
          playlistsStore.pinPlaylist(playlist.id);
        }}
        class="relative z-10 mt-2.5 w-full py-1 px-2.5 text-xs font-semibold rounded-lg bg-brand-main/80 hover:bg-brand-accent hover:text-brand-accent-contrast border border-brand-border/60 text-brand-text-secondary hover:border-transparent transition-colors duration-150 flex items-center justify-center gap-1.5 shadow-xs"
        title={i18n.t("playlists.makeActiveBtn")}
      >
        <Broadcast class="w-3.5 h-3.5 text-brand-accent-text group-hover:text-current" />
        <span>{i18n.t("playlists.makeActiveBtn")}</span>
      </button>
    {:else}
      <div
        class="mt-2.5 w-full py-1 px-2.5 text-xs font-semibold rounded-lg bg-brand-accent/15 text-brand-accent-text border border-brand-accent/30 flex items-center justify-center gap-1.5 select-none"
      >
        <Broadcast class="w-3.5 h-3.5 text-brand-accent-text animate-pulse" />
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
  {compact}
/>
