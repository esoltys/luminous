<script lang="ts">
  import { CheckIcon as Check, WarningCircleIcon as WarningCircle } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import { formatFileSize } from "../../utils/formatters";
  import Button from "../Button.svelte";
  import Checkbox from "../Checkbox.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
  import SettingsToggleRow from "../SettingsToggleRow.svelte";
  import OneDriveRestoreModal from "./OneDriveRestoreModal.svelte";

  let showRestoreModal = $state(false);
  let selectedFolders = $state<Record<string, boolean>>({});
  let applyAudioSetting = $state(true);

  $effect(() => {
    const s = onedriveStore.pendingSuggestions;
    if (s) {
      const next: Record<string, boolean> = {};
      for (const f of s.folders) next[f] = true;
      selectedFolders = next;
      applyAudioSetting = Boolean(s.audioOutputBackend || s.audioOutputDeviceId);
    }
  });

  const accountLabel = $derived(
    onedriveStore.displayName &&
      onedriveStore.email &&
      onedriveStore.displayName !== onedriveStore.email
      ? `${onedriveStore.displayName} (${onedriveStore.email})`
      : (onedriveStore.displayName ?? onedriveStore.email ?? "Microsoft"),
  );

  const lastBackupSummary = $derived.by(() => {
    if (!onedriveStore.lastBackupAtEpoch) {
      return i18n.t("onedrive.backupNever");
    }
    const when = new Date(onedriveStore.lastBackupAtEpoch * 1000).toLocaleString();
    const size =
      onedriveStore.lastBackupSizeBytes != null
        ? formatFileSize(onedriveStore.lastBackupSizeBytes)
        : "";
    return size ? i18n.t("onedrive.backupLastSummary", { when, size }) : when;
  });

  async function applySuggestions() {
    const folders = Object.entries(selectedFolders)
      .filter(([, checked]) => checked)
      .map(([folder]) => folder);
    await onedriveStore.applyRestoreSuggestions(folders, applyAudioSetting);
  }
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    {i18n.t("onedrive.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionAccount")}>
    <div class="flex flex-col gap-3">
      <div class="flex items-center justify-between gap-4">
        {#if onedriveStore.signedIn}
          <span
            class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium min-w-0"
          >
            <Check class="w-3 h-3 shrink-0" />
            <span class="truncate">{accountLabel}</span>
          </span>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => onedriveStore.signOut()}
            class="text-xs text-brand-text-secondary hover:text-brand-text-primary shrink-0"
          >
            {i18n.t("onedrive.signOut")}
          </Button>
        {:else}
          <span class="text-xs text-brand-text-secondary">
            {onedriveStore.busy ? i18n.t("onedrive.signingIn") : i18n.t("onedrive.notSignedIn")}
          </span>
          <Button
            variant="secondary"
            size="sm"
            disabled={onedriveStore.busy || !onedriveStore.clientConfigured}
            onclick={() => onedriveStore.signIn()}
            class="shrink-0"
          >
            {onedriveStore.busy ? i18n.t("onedrive.signingIn") : i18n.t("onedrive.signIn")}
          </Button>
        {/if}
      </div>

      {#if !onedriveStore.signedIn && !onedriveStore.clientConfigured}
        <p class="text-[11px] text-brand-text-secondary">
          {i18n.t("onedrive.notConfiguredHint")}
        </p>
      {/if}

      {#if onedriveStore.error}
        <p
          class="flex items-start gap-1.5 text-xs text-brand-text-primary leading-relaxed"
          role="alert"
        >
          <WarningCircle
            class="w-4 h-4 shrink-0 mt-0.5 text-brand-accent-text"
            aria-hidden="true"
          />
          <span>{onedriveStore.error}</span>
        </p>
      {/if}
    </div>
  </SettingsDetailSection>

  <SettingsDetailSection title={i18n.t("onedrive.sectionBackups")}>
    <div class="flex flex-col gap-3">
      <SettingsToggleRow
        label={i18n.t("onedrive.autoBackupLabel")}
        hint={i18n.t("onedrive.autoBackupHint")}
        checked={onedriveStore.backupEnabled}
        disabled={!onedriveStore.signedIn || onedriveStore.backupBusy}
        onchange={(v) => onedriveStore.setBackupEnabled(v)}
      />

      <div class="flex items-center justify-between gap-4 pt-1">
        <span class="text-xs text-brand-text-secondary">{lastBackupSummary}</span>
        <div class="flex items-center gap-2 shrink-0">
          <Button
            variant="secondary"
            size="sm"
            disabled={!onedriveStore.signedIn || onedriveStore.backupBusy}
            onclick={() => onedriveStore.backupNow()}
          >
            {onedriveStore.backupBusy ? i18n.t("onedrive.backingUp") : i18n.t("onedrive.backupNow")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={!onedriveStore.signedIn || onedriveStore.backupBusy}
            onclick={() => (showRestoreModal = true)}
          >
            {i18n.t("onedrive.restoreFromOneDrive")}
          </Button>
        </div>
      </div>

      {#if onedriveStore.restoreReady}
        <div
          class="flex items-center justify-between gap-3 rounded-lg border border-brand-accent/30 bg-brand-accent/10 px-3 py-2"
        >
          <span class="text-xs text-brand-text-primary">
            {i18n.t("onedrive.restoreRestartPrompt")}
          </span>
          <Button
            variant="primary"
            size="sm"
            onclick={() => onedriveStore.relaunchAfterRestore()}
            class="shrink-0"
          >
            {i18n.t("onedrive.restartNow")}
          </Button>
        </div>
      {/if}

      {#if !onedriveStore.restoreReady && onedriveStore.pendingSuggestions}
        <div
          class="flex flex-col gap-2.5 rounded-lg border border-brand-border/70 bg-brand-surface-2/60 p-3"
        >
          <div class="flex flex-col gap-0.5">
            <span class="text-xs font-medium text-brand-text-primary">
              {i18n.t("onedrive.suggestionsTitle")}
            </span>
            <p class="text-[11px] text-brand-text-secondary">
              {i18n.t("onedrive.suggestionsHint")}
            </p>
          </div>
          {#each onedriveStore.pendingSuggestions.folders as folder (folder)}
            <Checkbox
              checked={selectedFolders[folder] ?? true}
              label={folder}
              onchange={(checked) => (selectedFolders = { ...selectedFolders, [folder]: checked })}
            />
          {/each}
          {#if onedriveStore.pendingSuggestions.audioOutputBackend || onedriveStore.pendingSuggestions.audioOutputDeviceId}
            <Checkbox
              bind:checked={applyAudioSetting}
              label={i18n.t("onedrive.suggestionsAudioLabel")}
            />
          {/if}
          <div class="flex items-center gap-2 pt-1">
            <Button variant="primary" size="sm" onclick={applySuggestions}>
              {i18n.t("onedrive.applySuggestions")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => onedriveStore.dismissRestoreSuggestions()}
            >
              {i18n.t("onedrive.dismissSuggestions")}
            </Button>
          </div>
        </div>
      {/if}

      {#if onedriveStore.backupError}
        <p
          class="flex items-start gap-1.5 text-xs text-brand-text-primary leading-relaxed"
          role="alert"
        >
          <WarningCircle
            class="w-4 h-4 shrink-0 mt-0.5 text-brand-accent-text"
            aria-hidden="true"
          />
          <span>{onedriveStore.backupError}</span>
        </p>
      {/if}
    </div>
  </SettingsDetailSection>
</div>

{#if showRestoreModal}
  <OneDriveRestoreModal onClose={() => (showRestoreModal = false)} />
{/if}
