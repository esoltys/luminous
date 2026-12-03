<script lang="ts">
  import {
    ArrowsClockwiseIcon as RefreshCw,
    ArrowSquareOutIcon as OpenInPicard,
    DiscIcon as DiscAlbum,
    EyeIcon as Eye,
    EyeSlashIcon as EyeSlash,
    MicrophoneStageIcon as Mic2,
    PencilSimpleIcon as Edit3,
    PlayIcon as Play,
    StackIcon as Layers,
    TrashIcon as Trash2,
    WrenchIcon as Wrench,
  } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { ffmpegStore } from "../stores/ffmpeg.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import type { AudioIssueItem, AudioIssueKey, Song } from "../types";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ViewInFilesItem from "./ViewInFilesItem.svelte";

  interface Props {
    x: number;
    y: number;
    item: AudioIssueItem;
    selectedItems: readonly AudioIssueItem[];
    showingIgnored?: boolean;
    onPlay: (songIds: number[]) => void;
    onAddToQueue: (songIds: number[]) => void;
    onReverify: (songIds: number[]) => void;
    onFixFile?: (songs: Song[]) => void;
    onIgnore?: (keys: AudioIssueKey[]) => void;
    onRestore?: (keys: AudioIssueKey[]) => void;
    onEditTags: (song: Song) => void;
    onEditBatchTags: (songs: Song[]) => void;
    onOpenInPicard: (songIds: number[]) => void;
    onGoToArtist: (artist: string) => void;
    onGoToAlbum: (album: string, songId: number) => void;
    onTrash: (songs: Song[]) => void;
    onClose: () => void;
  }

  let {
    x,
    y,
    item,
    selectedItems,
    showingIgnored = false,
    onPlay,
    onAddToQueue,
    onReverify,
    onFixFile,
    onIgnore,
    onRestore,
    onEditTags,
    onEditBatchTags,
    onOpenInPicard,
    onGoToArtist,
    onGoToAlbum,
    onTrash,
    onClose,
  }: Props = $props();

  const targetItems = $derived(selectedItems.length > 0 ? selectedItems : [item]);

  const uniqueSongs = $derived.by(() => {
    const byId = new Map<number, Song>();
    for (const entry of targetItems) {
      if (!byId.has(entry.song.id)) {
        byId.set(entry.song.id, entry.song);
      }
    }
    return [...byId.values()];
  });

  const uniqueSongIds = $derived(uniqueSongs.map((s) => s.id));
  const songCount = $derived(uniqueSongs.length);
  const issueKeys = $derived<AudioIssueKey[]>(
    targetItems.map((entry) => ({ song_id: entry.song.id, issue_code: entry.issue_code })),
  );

  const isSingleRow = $derived(targetItems.length === 1);
  const artistTarget = $derived(item.song.album_artist?.trim() || item.song.artist?.trim() || "");
  const albumTarget = $derived(item.song.album?.trim() || "");
  const canGoToArtist = $derived(isSingleRow && Boolean(artistTarget));
  const canGoToAlbum = $derived(isSingleRow && Boolean(albumTarget));
  const isEntryFixableNow = (entry: AudioIssueItem) =>
    entry.fixable && (entry.repair_kind !== "ffmpeg" || ffmpegStore.available);

  const fixableSongs = $derived.by(() => {
    const byId = new Map<number, Song>();
    for (const entry of targetItems) {
      if (isEntryFixableNow(entry) && !byId.has(entry.song.id)) {
        byId.set(entry.song.id, entry.song);
      }
    }
    return [...byId.values()];
  });
  const requiresFfmpeg = $derived(
    fixableSongs.length === 0 &&
      targetItems.some((entry) => entry.fixable && entry.repair_kind === "ffmpeg") &&
      !ffmpegStore.available,
  );
  const canFixFile = $derived(fixableSongs.length > 0 && Boolean(onFixFile));
</script>

<ContextMenu {x} {y} {onClose}>
  {#snippet children()}
    <ContextMenuItem
      icon={Play}
      accent
      isDefault
      label={songCount > 1
        ? i18n.t("playlists.contextMenuPlay")
        : i18n.t("playlists.contextMenuPlaySong")}
      onclick={() => {
        onPlay(uniqueSongIds);
        onClose();
      }}
    />

    <ContextMenuItem
      icon={Layers}
      label={i18n.t("playlists.contextMenuAddQueue", {}, "Add to Queue")}
      onclick={() => {
        onAddToQueue(uniqueSongIds);
        onClose();
      }}
    />

    <ContextMenuDivider />

    <ContextMenuItem
      icon={RefreshCw}
      label={i18n.t("curation.reverifyAction", {}, "Re-verify")}
      onclick={() => {
        onReverify(uniqueSongIds);
        onClose();
      }}
    />

    <ContextMenuItem
      icon={Wrench}
      label={fixableSongs.length > 1
        ? i18n.t(
            "curation.fixSelectedAction",
            { count: fixableSongs.length },
            `Fix Selected (${fixableSongs.length})`,
          )
        : i18n.t("curation.fixFileAction", {}, "Fix File")}
      disabled={!canFixFile}
      title={canFixFile
        ? undefined
        : requiresFfmpeg
          ? i18n.t(
              "curation.fixRequiresFfmpegTooltip",
              {},
              "Install or configure FFmpeg in Settings → Integrations to repair this issue",
            )
          : i18n.t(
              "curation.fixFileUnsupportedTooltip",
              {},
              "This issue cannot be repaired automatically",
            )}
      onclick={() => {
        if (canFixFile) {
          onFixFile?.(fixableSongs);
          onClose();
        }
      }}
    />

    {#if showingIgnored && onRestore}
      <ContextMenuItem
        icon={Eye}
        label={targetItems.length > 1
          ? i18n.t("curation.restoreWarningsAction", {}, "Restore Warnings")
          : i18n.t("curation.restoreWarningAction", {}, "Restore Warning")}
        onclick={() => {
          onRestore(issueKeys);
          onClose();
        }}
      />
    {:else if !showingIgnored && onIgnore}
      <ContextMenuItem
        icon={EyeSlash}
        label={targetItems.length > 1
          ? i18n.t("curation.ignoreWarningsAction", {}, "Ignore Warnings")
          : i18n.t("curation.ignoreWarningAction", {}, "Ignore Warning")}
        onclick={() => {
          onIgnore(issueKeys);
          onClose();
        }}
      />
    {/if}

    <ContextMenuDivider />

    <ContextMenuItem
      icon={Edit3}
      label={i18n.t("collection.editTagsTooltip")}
      onclick={() => {
        if (songCount === 1) {
          onEditTags(uniqueSongs[0]);
        } else {
          onEditBatchTags(uniqueSongs);
        }
        onClose();
      }}
    />

    <ContextMenuItem
      icon={OpenInPicard}
      label={i18n.t("picard.openInPicard")}
      disabled={!picardStore.available}
      title={!picardStore.available ? i18n.t("picard.notFoundTooltip") : undefined}
      onclick={() => {
        onOpenInPicard(uniqueSongIds);
        onClose();
      }}
    />

    {#if isSingleRow}
      <ContextMenuDivider />

      {#if canGoToArtist}
        <ContextMenuItem
          icon={Mic2}
          label={i18n.t("playlists.contextMenuGoArtist")}
          onclick={() => {
            onGoToArtist(artistTarget);
            onClose();
          }}
        />
      {/if}

      {#if canGoToAlbum}
        <ContextMenuItem
          icon={DiscAlbum}
          label={i18n.t("playlists.contextMenuGoAlbum")}
          onclick={() => {
            onGoToAlbum(albumTarget, item.song.id);
            onClose();
          }}
        />
      {/if}

      <ViewInFilesItem songId={item.song.id} {onClose} />
    {/if}

    <ContextMenuDivider />

    <ContextMenuItem
      icon={Trash2}
      destructive
      label={i18n.t("curation.moveToTrashAction", {}, "Move to Trash...")}
      onclick={() => {
        onTrash(uniqueSongs);
        onClose();
      }}
    />
  {/snippet}
</ContextMenu>
