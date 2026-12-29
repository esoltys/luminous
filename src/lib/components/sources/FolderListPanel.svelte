<!--
  @component
  The body of the Watched folders detail modal: one row per folder (badge, path, status or Locate…,
  and the sync / smart playlist / edit / stop-watching actions), the Default library picker and the
  empty state. The Add folder action sits in the modal header, owned by the page.
-->
<script lang="ts">
  import { displayPath } from "../../stores/displayPath.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { FolderIcon as Folder } from "phosphor-svelte";
  import { collectionStore } from "../../stores/collection.svelte";
  import { hierarchySidecarStore } from "../../stores/hierarchySidecar.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import type { SyncedFolderSuggestion } from "../../types";
  import { getDirectoryDisplayName } from "../../utils/pathUtils";
  import FolderRow from "./FolderRow.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Select from "../Select.svelte";

  let suggestions = $state<SyncedFolderSuggestion[]>([]);

  async function loadSuggestions() {
    try {
      const result = await invoke<SyncedFolderSuggestion[] | null>("sync_list_suggested_folders");
      suggestions = Array.isArray(result) ? result : [];
    } catch {
      suggestions = [];
    }
  }

  async function dismissSuggestion(sourceKey: string) {
    try {
      await invoke("sync_dismiss_suggested_folder", { sourceKey });
      suggestions = suggestions.filter((s) => s.sourceKey !== sourceKey);
    } catch (err) {
      console.error("Failed to dismiss suggested folder:", err);
    }
  }

  async function chooseFolderForSuggestion(sourceKey: string) {
    const added = await collectionStore.addDirectoryDialog();
    if (added) {
      await dismissSuggestion(sourceKey);
    }
  }

  onMount(() => {
    void loadSuggestions();
    let unlisten: (() => void) | undefined;
    listen("music-sources-changed", () => {
      void loadSuggestions();
    }).then((fn) => (unlisten = fn));
    return () => unlisten?.();
  });

  /** A failed link says why; otherwise a linked file that can't be loaded
   * (malformed JSON) stays flagged here until it's fixed. */
  let linkError = $state<string | null>(null);
  let defaultLibraryError = $derived(linkError ?? hierarchySidecarStore.errorText);

  async function handleDefaultLibraryChange(select: HTMLSelectElement) {
    linkError = null;
    try {
      await hierarchySidecarStore.set(select.value || null);
    } catch (e) {
      linkError = String(e);
      // The link was refused — put the picker back on what's actually linked.
      select.value = hierarchySidecarStore.path ?? "";
    }
  }
</script>

<div class="space-y-2">
  {#each collectionStore.directories as dir (dir.path)}
    <FolderRow directory={dir} />
  {/each}

  {#if collectionStore.directories.length > 0}
    <div class="flex items-center justify-between gap-4 pt-2">
      <div class="flex flex-col gap-0.5 min-w-0">
        <label for="default-library-select" class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.defaultLibraryLabel")}
        </label>
        <p class="text-xs text-brand-text-secondary">{i18n.t("settings.defaultLibraryHint")}</p>
        {#if defaultLibraryError}
          <InlineMessage role="alert">{defaultLibraryError}</InlineMessage>
        {/if}
      </div>
      <Select
        id="default-library-select"
        value={hierarchySidecarStore.path ?? ""}
        onchange={(e) => handleDefaultLibraryChange(e.currentTarget)}
        class="shrink-0 max-w-[45%] truncate bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
      >
        <option value="">{i18n.t("settings.defaultLibraryNone")}</option>
        {#each collectionStore.directories as dir (dir.path)}
          <option value={dir.path}>{getDirectoryDisplayName(dir)}</option>
        {/each}
      </Select>
    </div>
  {:else}
    <div
      class="border border-dashed border-brand-border rounded-xl px-6 py-12 text-center text-brand-text-secondary"
    >
      <Folder class="w-12 h-12 mx-auto mb-2 text-brand-text-secondary" />
      <h4 class="font-semibold text-brand-text-primary mb-1">
        {i18n.t("settings.noFoldersTitle")}
      </h4>
      <p class="text-xs text-brand-text-secondary mb-4 text-pretty">
        {i18n.t("settings.noFoldersText")}
      </p>
    </div>
  {/if}

  {#if suggestions.length > 0}
    <div class="pt-3 space-y-2 border-t border-brand-border/60">
      <div class="space-y-0.5">
        <h4 class="text-xs font-semibold text-brand-text-primary">
          {i18n.t("settings.suggestedFoldersTitle")}
        </h4>
        <p class="text-xs text-brand-text-secondary">
          {i18n.t("settings.suggestedFoldersHint")}
        </p>
      </div>
      {#each suggestions as suggestion (suggestion.sourceKey)}
        <div
          class="flex items-center justify-between gap-3 bg-brand-main border border-dashed border-brand-border rounded-xl p-3"
          data-testid="synced-folder-suggestion"
        >
          <div class="min-w-0 flex-1 space-y-0.5">
            <p
              class="text-xs text-brand-text-primary truncate"
              title={displayPath(suggestion.path)}
            >
              {suggestion.nickname || displayPath(suggestion.path)}
            </p>
            <p
              class="text-xs text-brand-text-secondary truncate"
              title={displayPath(suggestion.path)}
            >
              {displayPath(suggestion.path)}{#if suggestion.originDeviceName}
                · {suggestion.originDeviceName}{/if}
            </p>
          </div>
          <div class="flex items-center gap-2 shrink-0">
            <LinkButton
              tone="accent"
              onclick={() => chooseFolderForSuggestion(suggestion.sourceKey)}
              class="text-xs font-medium"
            >
              {i18n.t("settings.suggestedFolderChoose")}
            </LinkButton>
            <LinkButton
              onclick={() => dismissSuggestion(suggestion.sourceKey)}
              class="text-xs text-brand-text-secondary"
            >
              {i18n.t("common.dismiss")}
            </LinkButton>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>
