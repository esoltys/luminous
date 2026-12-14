<!--
  @component
  A device's "Folders on the device" modal: lets the user pick a built-in folder layout
  preset (Default / Alternative) or write a Custom template, with a live sample tree preview
  and an example path from the user's library. Uses `size="xl"` so the three preset cards sit
  side-by-side without cramping. Every change goes through `edit`, which saves it via the Sync tab.
-->
<script lang="ts">
  import { FolderIcon } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { DEVICE_FOLDER_PRESETS } from "../../utils/organizePresets";
  import type { DeviceProfile } from "../../types";
  import FolderTemplateEditor from "../FolderTemplateEditor.svelte";
  import SettingsDetailModal from "../SettingsDetailModal.svelte";
  import type { SettingsCardStatus } from "../settingsCards";

  let {
    profile,
    status,
    examplePath,
    edit,
    onClose,
  }: {
    /** The profile as edited, including edits not saved yet. */
    profile: DeviceProfile;
    status: SettingsCardStatus;
    /** Where an example song lands on the device under this profile; null while it loads. */
    examplePath: string | null;
    /** Applies a change to the profile and saves it. */
    edit: (change: (profile: DeviceProfile) => void) => void;
    onClose: () => void;
  } = $props();
</script>

<SettingsDetailModal title={i18n.t("devices.foldersOnDevice")} {status} size="xl" {onClose}>
  {#snippet icon()}
    <FolderIcon class="w-5 h-5 text-brand-accent-text" aria-hidden="true" />
  {/snippet}

  <FolderTemplateEditor
    presets={DEVICE_FOLDER_PRESETS}
    value={profile.layout.folderTemplate}
    onchange={(v) => edit((p) => (p.layout.folderTemplate = v))}
    inputId="device-folder-template"
  />

  {#if examplePath}
    <p class="text-xs text-brand-text-secondary font-mono break-all">{examplePath}</p>
  {/if}
</SettingsDetailModal>
