<!--
  @component
  The "Location" block shared by the local-tool detail modals (Picard, FFmpeg): a custom path
  input with Browse…, a status line that matches the overview card, the resolved path beneath it,
  and a recheck button. It owns loading and saving the custom path (`app_setting` `settingKey`),
  so the Settings page does not load settings it never shows. The caller passes already-translated
  text so each locale key stays greppable at its use site.
-->
<script lang="ts">
  import { displayPath, storedPath } from "../../stores/displayPath.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { isWindows } from "../../platform";
  import Button from "../Button.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import Input from "../Input.svelte";
  import SettingsStatusLine from "../SettingsStatusLine.svelte";
  import type { SettingsCardStatus } from "../settingsCards";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import { FolderOpenIcon as FolderOpen } from "phosphor-svelte";

  interface ToolStore {
    available: boolean;
    path: string | null;
    refresh: () => Promise<unknown>;
  }

  interface Labels {
    customPath: string;
    placeholder: string;
    browse: string;
    recheck: string;
    executableFilter: string;
  }

  let {
    store,
    settingKey,
    inputId,
    status,
    labels,
  }: {
    store: ToolStore;
    /** The `app_setting` key holding the custom path, e.g. `picard_path`. */
    settingKey: string;
    inputId: string;
    /** The same status the overview card shows, so card and modal always agree. */
    status: SettingsCardStatus;
    labels: Labels;
  } = $props();

  let customPath = $state("");
  let isRechecking = $state(false);

  async function saveCustomPath() {
    await invoke("set_app_setting", { key: settingKey, value: customPath.trim() });
    await store.refresh();
  }

  async function browse() {
    const selected = await open({
      multiple: false,
      title: labels.browse,
      filters: isWindows ? [{ name: labels.executableFilter, extensions: ["exe"] }] : undefined,
    });
    if (selected && typeof selected === "string") {
      customPath = selected;
      await saveCustomPath();
    }
  }

  async function recheck() {
    isRechecking = true;
    try {
      await store.refresh();
    } finally {
      isRechecking = false;
    }
  }

  onMount(async () => {
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      customPath = settings?.[settingKey] ?? "";
    } catch (e) {
      console.error(`Failed to load ${settingKey} on mount:`, e);
    }
  });
</script>

<div class="flex flex-col gap-1.5">
  <label for={inputId} class="label-field text-brand-text-secondary">
    {labels.customPath}
  </label>
  <div class="flex items-center gap-2">
    <div class="max-w-md flex-1">
      <Input
        id={inputId}
        type="text"
        bind:value={() => displayPath(customPath), (v) => (customPath = storedPath(v))}
        onchange={saveCustomPath}
        placeholder={labels.placeholder}
        class="w-full"
      />
    </div>
    <Button onclick={browse} variant="secondary" size="sm">
      <FolderOpen class="w-4 h-4" />
      {labels.browse}
    </Button>
  </div>

  <div class="flex items-start gap-2 pt-1">
    <div class="flex flex-col gap-0.5 min-w-0 flex-1">
      <SettingsStatusLine {status} />
      {#if store.available && store.path}
        <p class="text-xs text-brand-text-secondary ps-5.5 min-w-0 wrap-anywhere">
          {displayPath(store.path)}
        </p>
      {/if}
    </div>
    <IconActionButton
      variant="ghost"
      size="sm"
      onclick={recheck}
      disabled={isRechecking}
      title={labels.recheck}
    >
      {#snippet icon()}
        <RefreshCw class="w-3.5 h-3.5 {isRechecking ? 'animate-spin' : ''}" />
      {/snippet}
    </IconActionButton>
  </div>
</div>
