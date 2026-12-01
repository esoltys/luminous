<script lang="ts">
  import { isRemoteSource as isRemoteSourceOf } from "../utils/remoteSource";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import {
    SlidersIcon as Sliders,
    FloppyDiskIcon as Save,
    CircleNotchIcon as LoaderCircle,
    StackIcon as Layers,
    ImageBrokenIcon as ImageOff,
    CloudIcon,
  } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import { ALBUM_TAG_SAVE_TASK_ID, collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import Modal from "./Modal.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import Button from "./Button.svelte";
  import CoverArt from "./CoverArt.svelte";
  import type { FileSource, Song } from "../types";
  import { filesStore } from "../stores/files.svelte";
  import { scanFolder } from "./files/folderActions";
  import {
    SharedTagFields,
    librarySongs,
    type SharedTagValues,
  } from "../utils/sharedTagFields.svelte";
  import SharedTagFormFields from "./SharedTagFormFields.svelte";

  interface Props {
    songIds?: number[];
    filePaths?: string[];
    title?: string;
    source?: FileSource;
    folderPath?: string[];
    folderName?: string;
    /** The edited tracks' current tags, when the caller already has them;
        otherwise they're read from the tracks themselves. */
    initialTracks?: (SharedTagValues & Pick<Song, "artist">)[];
    hasEmbeddedArt?: boolean;
    /** Album-level art overrides (see AlbumItem.art_automatic/art_manual) — take
        precedence over any single track's embedded art, same as CoverArt.svelte's
        own precedence when both are passed through. */
    initialArtAutomatic?: string | null;
    initialArtManual?: string | null;
    onClose: () => void;
    onSave?: () => void;
  }

  let {
    songIds = [],
    filePaths = [],
    title = "",
    source,
    folderPath,
    folderName,
    initialTracks = [],
    hasEmbeddedArt = false,
    initialArtAutomatic = null,
    initialArtManual = null,
    onClose,
    onSave,
  }: Props = $props();

  const tracksCount = $derived((songIds?.length ?? 0) + (filePaths?.length ?? 0));

  const fields = new SharedTagFields();
  // svelte-ignore state_referenced_locally
  fields.reset(initialTracks);
  // svelte-ignore state_referenced_locally
  let hasEmbeddedArtState = $state(hasEmbeddedArt);

  // Remote songs (WebDAV #682, OpenSubsonic #916) have no local file Luminous can write lofty tags to,
  // and there's no write-back to the remote server -- edits here only ever
  // reach Luminous's own DB. A representative track's path is enough since
  // an album's tracks all share one source.
  let isRemoteSource = $derived.by(() => {
    if (songIds.length > 0) {
      const sample = collectionStore.songs.find((s) => s.id === songIds[0]);
      return isRemoteSourceOf(sample);
    }
    return false;
  });

  onMount(async () => {
    if (initialTracks.length > 0) return;
    try {
      const tracks: (SharedTagValues & Pick<Song, "artist" | "art_embedded">)[] =
        songIds.length > 0 ? await librarySongs(songIds) : [];
      for (const path of filePaths) {
        try {
          tracks.push(
            await invoke<SharedTagValues & Pick<Song, "artist" | "art_embedded">>(
              "get_file_song_details",
              { path },
            ),
          );
        } catch (err) {
          console.error("Failed to get file tags:", err);
        }
      }
      fields.reset(tracks);
      if (tracks.some((t) => t.art_embedded)) hasEmbeddedArtState = true;
    } catch (err) {
      console.error("Failed to preload file metadata for batch tag editing:", err);
    }
  });

  let isClearingArt = $state(false);
  let showClearArtConfirm = $state(false);

  async function handleClearArt() {
    isClearingArt = true;
    try {
      const count = await invoke<number>("clear_album_cover_art", { songIds });

      await collectionStore.refreshStats();
      await collectionStore.refreshLibrary();

      toastStore.show(i18n.plural("albumTagEditor.clearArtSuccess", count), "success");
      if (onSave) onSave();
      onClose();
    } catch (e: any) {
      console.error("Failed to clear album artwork:", e);
      toastStore.show(i18n.t("albumTagEditor.clearArtFailedPrefix") + e.toString(), "error");
    } finally {
      isClearingArt = false;
      showClearArtConfirm = false;
    }
  }

  // See ALBUM_TAG_SAVE_TASK_ID: one batch save at a time.
  const saveInProgress = $derived(tasksStore.isTaskActive(ALBUM_TAG_SAVE_TASK_ID));

  /**
   * Closes the editor at once and saves in the background. A batch save over a
   * network share can take minutes, and the task toast already shows its
   * progress and any failure; keeping the modal open meant a spinner animating
   * over the whole window for that long (#2427).
   */
  async function handleSave() {
    if (saveInProgress) return;
    // Captured before closing: the editor unmounts, so its props and fields
    // can't be read after the first await.
    const albumName = fields.album.value || i18n.t("collection.unknownAlbum");
    const ids = [...songIds];
    const paths = [...filePaths];
    const edit = $state.snapshot(fields.edit);
    const folder = source && folderPath ? { source, path: folderPath } : null;
    const done = onSave;

    tasksStore.startTask({
      id: ALBUM_TAG_SAVE_TASK_ID,
      label: i18n.t(
        "tasks.savingAlbumTags",
        { album: albumName },
        `Saving tags for ${albumName}...`,
      ),
      total: tracksCount,
      contextName: albumName,
    });
    onClose();

    try {
      if (ids.length > 0) {
        await invoke("save_album_tags", { songIds: ids, edit });
      }
      if (paths.length > 0) {
        await invoke("save_batch_file_tags", { paths, edit });
        if (folder) await scanFolder(folder.source, folder.path);
        filesStore.reloadFolder();
      }

      tasksStore.completeTask(
        ALBUM_TAG_SAVE_TASK_ID,
        i18n.t("tasks.albumTagsSaved", { album: albumName }, `Saved tags for ${albumName}`),
      );
      await collectionStore.refreshStats();
      await collectionStore.refreshLibrary();
      done?.();
    } catch (e: any) {
      console.error("Failed to save album tags:", e);
      const errMsg = e.toString();
      tasksStore.failTask(ALBUM_TAG_SAVE_TASK_ID, errMsg);
      toastStore.show(i18n.t("albumTagEditor.saveFailedPrefix") + errMsg, "error");
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      const target = e.target as HTMLElement;
      if (target.tagName === "BUTTON" || target.tagName === "TEXTAREA") return;
      e.preventDefault();
      handleSave();
    }
  }
</script>

<Modal {onClose} onKeydown={handleKeydown}>
  <div
    class="h-14 flex items-center justify-between px-6 border-b border-brand-border shrink-0 bg-brand-main"
  >
    <div class="flex items-center gap-2">
      <Sliders class="w-4 h-4 text-brand-accent-text" />
      <h3 class="text-sm font-bold">{title || i18n.t("albumTagEditor.title")}</h3>
    </div>
    <button
      onclick={onClose}
      class="text-brand-text-secondary hover:text-brand-text-primary transition-colors disabled:opacity-50"
    >
      <X class="w-4 h-4" />
    </button>
  </div>

  <div class="flex-1 overflow-y-auto p-6 max-h-[calc(100vh-200px)]">
    <div class="flex flex-col gap-4">
      {#if isRemoteSource}
        <div
          class="flex items-start gap-2.5 bg-brand-main border border-brand-border rounded-lg p-2.5 text-brand-text-secondary text-xs"
        >
          <CloudIcon class="w-4 h-4 shrink-0 mt-0.5" />
          <span>{i18n.t("albumTagEditor.remoteSourceNote")}</span>
        </div>
      {/if}

      <div class="flex items-center gap-3">
        <CoverArt
          songId={songIds[0]}
          artEmbedded={hasEmbeddedArtState}
          artAutomatic={initialArtAutomatic}
          artManual={initialArtManual}
          sizeClass="w-12 h-12 rounded"
        />
        <div class="flex-1 flex flex-col gap-1 min-w-0">
          <span class="label-field text-brand-text-secondary">
            {i18n.t("albumTagEditor.artworkField")}
          </span>
          <span class="text-xs text-brand-text-secondary">
            {hasEmbeddedArtState
              ? i18n.t("albumTagEditor.artworkEmbedded")
              : i18n.t("albumTagEditor.artworkNotEmbedded")}
          </span>
        </div>
        {#if !isRemoteSource}
          <Button
            onclick={() => {
              showClearArtConfirm = true;
            }}
            disabled={!hasEmbeddedArtState || saveInProgress || isClearingArt}
            variant="secondary"
            size="sm"
          >
            {#if isClearingArt}
              <LoaderCircle class="w-3.5 h-3.5 animate-spin" />
              <span>{i18n.t("albumTagEditor.clearingArt")}</span>
            {:else}
              <ImageOff class="w-3.5 h-3.5" />
              <span>{i18n.t("albumTagEditor.clearArtBtn")}</span>
            {/if}
          </Button>
        {/if}
      </div>

      <SharedTagFormFields {fields} />
    </div>
  </div>

  <div
    class="h-16 flex items-center justify-between px-6 border-t border-brand-border bg-brand-main shrink-0"
  >
    <div class="flex items-center gap-2 text-xs font-medium text-brand-text-secondary">
      <Layers class="w-3.5 h-3.5 text-brand-accent-text shrink-0" />
      <span>{i18n.plural("albumTagEditor.tracksAffected", tracksCount)}</span>
    </div>

    <div class="flex items-center gap-3">
      <Button onclick={onClose} variant="secondary" size="sm">
        {i18n.t("albumTagEditor.cancelBtn")}
      </Button>
      <Button onclick={handleSave} disabled={saveInProgress} variant="primary" size="sm">
        <Save class="w-3.5 h-3.5" />
        <span>{i18n.t("albumTagEditor.saveBtn")}</span>
      </Button>
    </div>
  </div>
</Modal>

{#if showClearArtConfirm}
  <ConfirmDialog
    title={i18n.t("albumTagEditor.clearArtConfirmTitle")}
    message={i18n.t("albumTagEditor.clearArtConfirmMessage")}
    confirmLabel={i18n.t("albumTagEditor.clearArtBtn")}
    cancelLabel={i18n.t("albumTagEditor.cancelBtn")}
    onConfirm={handleClearArt}
    onCancel={() => {
      showClearArtConfirm = false;
    }}
  />
{/if}
