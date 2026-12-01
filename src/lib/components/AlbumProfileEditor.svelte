<script lang="ts">
  import { isRemotePath } from "../utils/remoteSource";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import {
    TrashIcon as Trash2,
    GlobeIcon as Globe,
    LinkIcon,
    DiscIcon as Disc,
    FloppyDiskIcon as Save,
    CircleNotchIcon as LoaderCircle,
    StackIcon as Layers,
    ImageBrokenIcon as ImageOff,
    CloudIcon,
    FolderOpenIcon as FolderOpen,
    PencilSimpleIcon as Pencil,
  } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import Plus from "./PlusIcon.svelte";
  import Button from "./Button.svelte";
  import MarkdownEditor from "./MarkdownEditor.svelte";
  import CoverArt from "./CoverArt.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import { ALBUM_TAG_SAVE_TASK_ID, collectionStore } from "../stores/collection.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { portal } from "../utils/portal";
  import SocialIcon from "./SocialIcon.svelte";
  import { ALBUM_LINK_PLATFORMS, getPlatformInfo, localizePlatform } from "../utils/artistSocials";
  import { getAlbumFolderPath } from "../utils/pathUtils";
  import type { AlbumProfile, AlbumLink, Song } from "../types";
  import {
    SharedTagFields,
    librarySongs,
    type SharedTagValues,
  } from "../utils/sharedTagFields.svelte";
  import SharedTagFormFields from "./SharedTagFormFields.svelte";

  let {
    albumName,
    artistName,
    songIds = [],
    initialTracks = [],
    hasEmbeddedArt = false,
    initialArtAutomatic = null,
    initialArtManual = null,
    onClose,
    onSaved,
  }: {
    albumName: string;
    artistName?: string | null;
    /** Song ids this album's embedded-tag fields (below) apply to — same
        shape as {@link import("./AlbumTagEditor.svelte")}, which this editor
        subsumes for the album detail view (#962: having two separate "Edit
        Album..." entries there, each writing a different disagreeing tag
        list, was the actual bug). */
    songIds?: number[];
    /** The edited tracks' current tags, when the caller has them; otherwise
        they're looked up by `songIds`. */
    initialTracks?: (SharedTagValues & Pick<Song, "artist">)[];
    hasEmbeddedArt?: boolean;
    initialArtAutomatic?: string | null;
    initialArtManual?: string | null;
    onClose: () => void;
    onSaved?: (profile: AlbumProfile) => void;
  } = $props();

  // The form is a snapshot of the album taken when the editor mounts (callers
  // mount it per edit), and nothing reactive may re-seed it: handleSave's own
  // saveAlbumProfile() updates the profile store before save_album_tags lands,
  // so a re-seed mid-save would put the stale pre-save tags back in the form.

  // -- Curated profile fields (description/website/links; album_profiles table) --
  // svelte-ignore state_referenced_locally
  const existingProfile = collectionStore.getAlbumProfile(albumName);
  let website = $state(existingProfile?.website ?? "");
  let description = $state(existingProfile?.description ?? "");
  let links = $state<AlbumLink[]>(existingProfile?.links?.map((l) => ({ ...l })) ?? []);

  // -- Embedded ID3 tag fields (songs.genre and friends; save_album_tags) --
  const fields = new SharedTagFields();
  onMount(async () => {
    try {
      fields.reset(initialTracks.length > 0 ? initialTracks : await librarySongs(songIds));
    } catch (err) {
      // Unloaded fields stay blank and unedited, so a save keeps every tag.
      console.error("Failed to load the album's tags:", err);
    }
  });

  let isSaving = $state(false);
  // Writing tags while another batch save is still writing them races it.
  const tagSaveBlocked = $derived(
    songIds.length > 0 && tasksStore.isTaskActive(ALBUM_TAG_SAVE_TASK_ID),
  );
  let isMarkdownEditorOpen = $state(false);

  // Remote songs (WebDAV #682, OpenSubsonic #916) have no local file Luminous can write lofty tags to,
  // and there's no write-back to the remote server -- edits here only ever
  // reach Luminous's own DB. A representative track's path is enough since
  // an album's tracks all share one source.
  let samplePath = $derived.by(
    () => collectionStore.songs.find((s) => s.id === songIds[0])?.path ?? "",
  );
  let isRemoteSource = $derived(isRemotePath(samplePath));
  let albumFolderPath = $derived.by(() => {
    const paths = songIds
      .map((id) => collectionStore.songs.find((s) => s.id === id)?.path)
      .filter((p): p is string => Boolean(p));
    return getAlbumFolderPath(paths);
  });

  function handleAddLink() {
    links = [...links, { platform: "bandcamp", handle_or_url: "" }];
  }

  function handleRemoveLink(index: number) {
    links = links.filter((_, i) => i !== index);
  }

  let isOpeningFolder = $state(false);

  async function handleOpenFolder() {
    isOpeningFolder = true;
    try {
      await invoke("open_song_folder", { songIds });
    } catch (e: any) {
      console.error("Failed to open containing folder:", e);
      toastStore.show(
        i18n.t("albumTagEditor.openFolderFailedPrefix", {}, "Failed to open folder: ") +
          e.toString(),
        "error",
      );
    } finally {
      isOpeningFolder = false;
    }
  }

  let isClearingArt = $state(false);
  let showClearArtConfirm = $state(false);

  async function handleClearArt() {
    isClearingArt = true;
    try {
      const count = await invoke<number>("clear_album_cover_art", { songIds });

      await collectionStore.refreshStats();
      await collectionStore.refreshLibrary();

      toastStore.show(i18n.plural("albumTagEditor.clearArtSuccess", count), "success");
    } catch (e: any) {
      console.error("Failed to clear album artwork:", e);
      toastStore.show(i18n.t("albumTagEditor.clearArtFailedPrefix") + e.toString(), "error");
    } finally {
      isClearingArt = false;
      showClearArtConfirm = false;
    }
  }

  async function handleSave() {
    if (!albumName.trim() || tagSaveBlocked) return;
    isSaving = true;
    try {
      const cleanLinks = links
        .filter((l) => l.handle_or_url.trim() !== "")
        .map((l) => ({
          platform: l.platform,
          handle_or_url: l.handle_or_url.trim(),
        }));

      const profile: AlbumProfile = {
        album_key: albumName,
        artist_key: artistName || null,
        website: website.trim() || null,
        links: cleanLinks,
        description: description.trim() || null,
      };

      const targetAlbumName = fields.album.value || albumName || i18n.t("collection.unknownAlbum");
      if (songIds.length > 0) {
        tasksStore.startTask({
          id: ALBUM_TAG_SAVE_TASK_ID,
          label: i18n.t(
            "tasks.savingAlbumTags",
            { album: targetAlbumName },
            `Saving tags for ${targetAlbumName}...`,
          ),
          total: songIds.length,
          contextName: targetAlbumName,
        });
      }

      const savePromises: Promise<unknown>[] = [collectionStore.saveAlbumProfile(profile)];
      if (songIds.length > 0) {
        savePromises.push(invoke("save_album_tags", { songIds, edit: fields.edit }));
      }

      const [saved] = await Promise.all(savePromises);

      if (songIds.length > 0) {
        tasksStore.completeTask(
          ALBUM_TAG_SAVE_TASK_ID,
          i18n.t(
            "tasks.albumTagsSaved",
            { album: targetAlbumName },
            `Saved tags for ${targetAlbumName}`,
          ),
        );
        await collectionStore.refreshStats();
      } else {
        toastStore.show(
          i18n.t("albumProfileEditor.savedSuccess", {}, "Album details updated"),
          "success",
        );
      }
      await collectionStore.refreshLibrary();

      onSaved?.(saved as AlbumProfile);
      onClose();
    } catch (e) {
      console.error("Failed to save album details:", e);
      if (songIds.length > 0) {
        tasksStore.failTask(ALBUM_TAG_SAVE_TASK_ID, String(e));
      }
      toastStore.show(
        i18n.t("albumProfileEditor.savedError", {}, "Failed to save album details"),
        "error",
      );
    } finally {
      isSaving = false;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && !isSaving) {
      onClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  use:portal
  class="fixed inset-0 z-50 flex items-center justify-center p-4 sm:p-6 modal-scrim"
  role="dialog"
  aria-modal="true"
  aria-labelledby="album-editor-title"
  tabindex="-1"
  onclick={(e) => {
    if (e.target === e.currentTarget && !isSaving) onClose();
  }}
>
  <div
    class="bg-brand-sidebar border border-brand-border rounded-xl shadow-2xl w-full max-w-xl max-h-[90vh] flex flex-col overflow-hidden text-brand-text-primary"
    onclick={(e) => e.stopPropagation()}
    role="document"
  >
    <!-- Header -->
    <div
      class="flex items-center justify-between px-4 sm:px-6 py-3.5 sm:py-4 border-b border-brand-border bg-brand-sidebar/80 shrink-0"
    >
      <div class="flex items-center gap-2.5 min-w-0">
        <Disc class="w-5 h-5 text-brand-accent shrink-0" />
        <h2
          id="album-editor-title"
          class="text-base sm:text-lg font-bold text-brand-text-primary truncate"
        >
          {i18n.t("albumProfileEditor.title", {}, "Edit Album Details")}:
          <span class="text-brand-text-primary font-semibold">{albumName}</span>
        </h2>
      </div>
      <button
        onclick={onClose}
        class="p-1.5 text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-accent/10 rounded-md transition-colors shrink-0 cursor-pointer"
        aria-label={i18n.t("common.closeDialog")}
      >
        <X class="w-4 h-4" />
      </button>
    </div>

    <!-- Body Form -->
    <div class="p-4 sm:p-6 overflow-y-auto flex-1 min-h-0 flex flex-col gap-4 sm:gap-5 text-sm">
      {#if isRemoteSource}
        <div
          class="flex items-start gap-2.5 bg-brand-main border border-brand-border rounded-lg p-2.5 text-brand-text-secondary text-xs"
        >
          <CloudIcon class="w-4 h-4 shrink-0 mt-0.5" />
          <span>{i18n.t("albumTagEditor.remoteSourceNote")}</span>
        </div>
      {/if}

      {#if songIds.length > 0}
        <!-- Location -->
        <div class="flex items-center gap-3">
          <div class="flex-1 flex flex-col gap-1 min-w-0">
            <span class="label-field text-brand-text-secondary">
              {i18n.t("albumTagEditor.locationField")}
            </span>
            <span class="text-xs text-brand-text-secondary break-all select-text">
              {albumFolderPath}
            </span>
          </div>
          {#if !isRemoteSource}
            <Button
              onclick={handleOpenFolder}
              disabled={isSaving || isOpeningFolder}
              variant="secondary"
              size="sm"
            >
              <FolderOpen class="w-3.5 h-3.5" />
              {i18n.t("albumTagEditor.openFolderBtn", {}, "Open Folder")}
            </Button>
          {/if}
        </div>

        <!-- Artwork -->
        <div class="flex items-center gap-3">
          <CoverArt
            songId={songIds[0]}
            artEmbedded={hasEmbeddedArt}
            artAutomatic={initialArtAutomatic}
            artManual={initialArtManual}
            sizeClass="w-12 h-12 rounded"
          />
          <div class="flex-1 flex flex-col gap-1 min-w-0">
            <span class="label-field text-brand-text-secondary">
              {i18n.t("albumTagEditor.artworkField")}
            </span>
            <span class="text-xs text-brand-text-secondary">
              {hasEmbeddedArt
                ? i18n.t("albumTagEditor.artworkEmbedded")
                : i18n.t("albumTagEditor.artworkNotEmbedded")}
            </span>
          </div>
          {#if !isRemoteSource}
            <Button
              onclick={() => {
                showClearArtConfirm = true;
              }}
              disabled={!hasEmbeddedArt || isSaving || isClearingArt}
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

        <!-- Album / Artist / Composer / Genre / Year / Original Year / Language / Grouping / Disc (embedded file tags) -->
        <SharedTagFormFields {fields} disabled={isSaving} />
      {/if}

      <!-- Description / Liner Notes Field -->
      <div class="flex flex-col gap-1.5">
        <div class="flex items-center justify-between">
          <label for="album-description" class="label-field text-brand-text-secondary">
            {i18n.t("albumProfileEditor.description", {}, "Description & Liner Notes")}
          </label>
          <button
            type="button"
            onclick={() => {
              isMarkdownEditorOpen = true;
            }}
            class="inline-flex items-center gap-1 text-xs text-brand-accent hover:underline cursor-pointer"
            title={i18n.t(
              "albumProfileEditor.editMarkdownTooltip",
              {},
              "Open roomy Markdown editor",
            )}
          >
            <Pencil class="w-3 h-3" />
            <span>{i18n.t("albumProfileEditor.editMarkdownBtn", {}, "Edit Markdown")}</span>
          </button>
        </div>
        <textarea
          id="album-description"
          bind:value={description}
          rows="4"
          placeholder={i18n.t(
            "albumProfileEditor.descriptionPlaceholder",
            {},
            "Add album background, liner notes, recording details, or reviews (Markdown links supported e.g. [Review](https://...))...",
          )}
          class="w-full px-3 py-2 rounded-lg bg-brand-main/50 border border-brand-border text-brand-text-primary placeholder:text-brand-text-secondary focus:outline-none focus:border-brand-accent focus:ring-1 focus:ring-brand-accent resize-none transition-colors"
        ></textarea>
      </div>

      <!-- Release Website / Official Page Field -->
      <div class="flex flex-col gap-1.5">
        <label
          for="album-website"
          class="label-field text-brand-text-secondary flex items-center gap-1.5"
        >
          <Globe class="w-3.5 h-3.5 text-brand-accent" />
          {i18n.t("albumProfileEditor.website", {}, "Official Page / Store")}
        </label>
        <input
          id="album-website"
          type="text"
          bind:value={website}
          placeholder={i18n.t(
            "albumProfileEditor.websitePlaceholder",
            {},
            "https://artist.com/album or www.artist.com/album",
          )}
          class="w-full px-3 py-2 rounded-lg bg-brand-main/50 border border-brand-border text-brand-text-primary placeholder:text-brand-text-secondary focus:outline-none focus:border-brand-accent focus:ring-1 focus:ring-brand-accent transition-colors"
        />
      </div>

      <!-- Release Links (Bandcamp, Discogs, Spotify, etc.) -->
      <div class="flex flex-col gap-2.5">
        <div class="flex items-center justify-between">
          <label class="label-field text-brand-text-secondary flex items-center gap-1.5">
            <LinkIcon class="w-3.5 h-3.5 text-brand-accent" />
            {i18n.t("albumProfileEditor.links", {}, "Release & Source Links")}
          </label>
          <button
            type="button"
            onclick={handleAddLink}
            class="text-xs font-medium text-brand-text-primary hover:underline flex items-center gap-1 cursor-pointer"
          >
            <Plus class="w-3.5 h-3.5" />
            {i18n.t("albumProfileEditor.addLinkBtn", {}, "Add Link")}
          </button>
        </div>

        {#if links.length === 0}
          <div
            class="px-4 py-3 rounded-lg border border-dashed border-brand-border text-center text-xs text-brand-text-secondary"
          >
            {i18n.t(
              "albumProfileEditor.noLinks",
              {},
              'No release links added yet. Click "Add Link" to attach Bandcamp, Discogs, reviews, or streaming links.',
            )}
          </div>
        {:else}
          <div class="flex flex-col gap-2">
            {#each links as link, idx}
              {@const platformInfo = getPlatformInfo(link.platform)}
              <div class="flex flex-col sm:flex-row items-stretch sm:items-center gap-2">
                <!-- Platform Select -->
                <div class="relative sm:w-40 shrink-0">
                  <select
                    bind:value={link.platform}
                    class="w-full appearance-none pl-8 pr-6 py-1.5 rounded-lg bg-brand-main/50 border border-brand-border text-brand-text-primary text-xs focus:outline-none focus:border-brand-accent transition-colors"
                  >
                    {#each ALBUM_LINK_PLATFORMS as p (p.id)}
                      <option value={p.id}>
                        {p.id === "website"
                          ? i18n.t("albumProfileEditor.website", {}, "Official Page")
                          : p.id === "custom"
                            ? i18n.t("albumProfileEditor.customLink", {}, "Custom Link")
                            : localizePlatform(p).label}
                      </option>
                    {/each}
                  </select>
                  <div
                    class="absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none text-brand-text-secondary"
                  >
                    <SocialIcon platform={link.platform} size={14} />
                  </div>
                </div>

                <!-- Value / URL Input and Delete Button -->
                <div class="flex-1 flex items-center gap-2 min-w-0">
                  <input
                    type="text"
                    bind:value={link.handle_or_url}
                    placeholder={platformInfo.placeholder}
                    class="w-full min-w-0 px-3 py-1.5 rounded-lg bg-brand-main/50 border border-brand-border text-brand-text-primary text-xs placeholder:text-brand-text-secondary focus:outline-none focus:border-brand-accent focus:ring-1 focus:ring-brand-accent transition-colors"
                  />
                  <button
                    type="button"
                    onclick={() => handleRemoveLink(idx)}
                    class="p-1.5 text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10 rounded-md transition-colors shrink-0 cursor-pointer"
                    title={i18n.t("albumProfileEditor.removeLinkTooltip", {}, "Remove link")}
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <!-- Footer Buttons -->
    <div
      class="flex items-center justify-between gap-3 px-4 sm:px-6 py-3 sm:py-4 border-t border-brand-border bg-brand-sidebar/80 shrink-0"
    >
      {#if songIds.length > 0}
        <div class="flex items-center gap-2 text-xs font-medium text-brand-text-secondary">
          <Layers class="w-3.5 h-3.5 text-brand-accent shrink-0" />
          <span>{i18n.plural("albumTagEditor.tracksAffected", songIds.length)}</span>
        </div>
      {:else}
        <span></span>
      {/if}
      <div class="flex items-center gap-3">
        <Button onclick={onClose} disabled={isSaving} variant="secondary" size="sm">
          {i18n.t("albumProfileEditor.cancel", {}, "Cancel")}
        </Button>
        <Button
          onclick={handleSave}
          disabled={isSaving || tagSaveBlocked}
          variant="primary"
          size="sm"
        >
          {#if isSaving}
            <LoaderCircle class="w-3.5 h-3.5 animate-spin" />
            <span>{i18n.t("albumProfileEditor.saving", {}, "Saving...")}</span>
          {:else}
            <Save class="w-3.5 h-3.5" />
            <span>{i18n.t("albumProfileEditor.save", {}, "Save")}</span>
          {/if}
        </Button>
      </div>
    </div>
  </div>
</div>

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

<MarkdownEditor
  bind:isOpen={isMarkdownEditorOpen}
  title={i18n.t(
    "markdownEditor.albumTitle",
    { name: albumName },
    `Edit Album Description — ${albumName}`,
  )}
  initialValue={description}
  targetType="album"
  targetKey={albumName}
  onApply={(updated) => {
    description = updated;
  }}
  onClose={() => {
    isMarkdownEditorOpen = false;
  }}
/>
