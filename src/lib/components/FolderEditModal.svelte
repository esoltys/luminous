<script lang="ts">
  import { displayPath } from "../stores/displayPath.svelte";
  import { untrack } from "svelte";
  import type { MusicDirectory } from "../types";
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { hierarchySidecarStore } from "../stores/hierarchySidecar.svelte";
  import Button from "./Button.svelte";
  import Input from "./Input.svelte";
  import Modal from "./Modal.svelte";
  import LibraryBadge from "./LibraryBadge.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import { BADGE_ICON_CHOICES, BADGE_COLOR_CHOICES } from "../badgeChoices";
  import { FolderSimpleIcon as FolderSimple } from "phosphor-svelte";

  interface Props {
    directory: MusicDirectory;
    onClose: () => void;
    /** Saves the details somewhere other than a watched folder (a OneDrive folder); such a folder has no location to change. */
    onSave?: (details: {
      nickname: string | null;
      icon: string;
      color: string | null;
    }) => Promise<void>;
  }

  let { directory, onClose, onSave }: Props = $props();

  let nickname = $state(untrack(() => directory.nickname ?? ""));
  let selectedIcon = $state(untrack(() => directory.icon ?? "folder"));
  let selectedColor = $state<string | null>(untrack(() => directory.color ?? null));
  let saving = $state(false);

  const ICON_CHOICES = BADGE_ICON_CHOICES;
  const COLOR_CHOICES = BADGE_COLOR_CHOICES;

  let previewDirectory = $derived<MusicDirectory>({
    ...directory,
    nickname: nickname.trim() || null,
    icon: selectedIcon,
    color: selectedColor,
  });

  async function handleChangeLocation() {
    if (saving) return;
    saving = true;
    try {
      if (await collectionStore.relocateDirectoryDialog(directory.path)) {
        // The default library follows its folder to the new location.
        await hierarchySidecarStore.refresh().catch(() => {});
        onClose();
      }
    } finally {
      saving = false;
    }
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    saving = true;
    try {
      const details = {
        nickname: nickname.trim() || null,
        icon: selectedIcon,
        color: selectedColor,
      };
      if (onSave) await onSave(details);
      else await collectionStore.updateDirectoryMetadata(directory.id, details);
      onClose();
    } catch (err) {
      console.error("Failed to update directory metadata:", err);
      toastStore.show(
        i18n.t("settings.folderSaveFailedPrefix", {}, "Failed to save folder details: ") +
          String(err),
        "error",
      );
    } finally {
      saving = false;
    }
  }
</script>

<Modal
  title={i18n.t("settings.editFolderTitle")}
  subtitle={displayPath(directory.path)}
  {onClose}
  closeOnBackdropClick
>
  {#snippet icon()}
    <div class="p-2 rounded-xl bg-brand-accent/20 text-brand-accent-text shrink-0">
      <FolderSimple class="w-5 h-5" />
    </div>
  {/snippet}

  <form onsubmit={handleSubmit} class="p-6 flex-1 min-h-0 overflow-y-auto flex flex-col gap-5">
    <!-- Live Preview -->
    <div
      class="bg-brand-main/40 border border-brand-border/50 rounded-xl p-4 flex items-center justify-between gap-4"
    >
      <span class="label-field text-brand-text-secondary">
        {i18n.t("settings.folderPreview")}
      </span>
      <div>
        <LibraryBadge directory={previewDirectory} size="sm" />
      </div>
    </div>

    <!-- Nickname -->
    <div>
      <label for="folder-nickname-input" class="label-field block text-brand-text-secondary mb-1.5">
        {i18n.t("settings.folderNickname")}
      </label>
      <Input
        id="folder-nickname-input"
        type="text"
        bind:value={nickname}
        placeholder={i18n.t("settings.folderNicknamePlaceholder")}
        class="w-full"
      />
    </div>

    <!-- Icon Selection -->
    <div>
      <span class="label-field block text-brand-text-secondary mb-2">
        {i18n.t("settings.folderIcon")}
      </span>
      <div class="grid grid-cols-5 gap-2">
        {#each ICON_CHOICES as choice}
          {const Icon = $derived(choice.icon)}
          {const isSelected = $derived(selectedIcon === choice.id)}
          <button
            type="button"
            onclick={() => {
              selectedIcon = choice.id;
            }}
            class="flex flex-col items-center justify-center p-2.5 rounded-xl border transition-all duration-150 gap-1
                {isSelected
              ? 'bg-brand-accent/20 border-brand-accent text-brand-accent-text ring-1 ring-brand-accent'
              : 'bg-brand-main/40 border-brand-border/60 text-brand-text-secondary hover:text-brand-text-primary hover:border-brand-border'}"
            title={i18n.t(choice.label)}
          >
            <Icon class="w-5 h-5" />
            <span class="text-[10px] font-medium truncate max-w-full">
              {i18n.t(choice.label)}
            </span>
          </button>
        {/each}
      </div>
    </div>

    <!-- Color Selection -->
    <div>
      <span class="label-field block text-brand-text-secondary mb-2">
        {i18n.t("settings.folderColor")}
      </span>
      <ColorPicker
        choices={COLOR_CHOICES}
        value={selectedColor}
        onchange={(v) => {
          selectedColor = v;
        }}
      />
    </div>

    <!-- Location -->
    <div>
      <span class="label-field block text-brand-text-secondary mb-1.5">
        {i18n.t("settings.folderLocation")}
      </span>
      <div class="flex items-center justify-between gap-3">
        <p class="text-xs text-brand-text-primary break-all min-w-0">
          {displayPath(directory.path)}
        </p>
        {#if !onSave}
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onclick={handleChangeLocation}
            disabled={saving}
          >
            {i18n.t("settings.folderChangeLocation")}
          </Button>
        {/if}
      </div>
      {#if !onSave}
        <p class="text-xs text-brand-text-secondary mt-1.5 text-pretty">
          {i18n.t("settings.folderLocateHint")}
        </p>
      {/if}
    </div>

    <!-- Footer Buttons -->
    <div class="flex items-center justify-end gap-3 pt-4 border-t border-brand-border/60 mt-2">
      <Button type="button" variant="secondary" onclick={onClose} disabled={saving}>
        {i18n.t("settings.cancel")}
      </Button>
      <Button type="submit" variant="primary" disabled={saving}>
        {saving ? i18n.t("settings.saving") : i18n.t("settings.saveChanges")}
      </Button>
    </div>
  </form>
</Modal>
