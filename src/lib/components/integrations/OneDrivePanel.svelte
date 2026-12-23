<script lang="ts">
  import { displayPath } from "../../stores/displayPath.svelte";
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    CircleNotchIcon as LoaderCircle,
    WarningCircleIcon as WarningCircle,
  } from "phosphor-svelte";
  import { collectionStore } from "../../stores/collection.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import { toastStore } from "../../stores/toast.svelte";
  import { formatFileSize } from "../../utils/formatters";
  import Button from "../Button.svelte";
  import Checkbox from "../Checkbox.svelte";
  import Select from "../Select.svelte";
  import SettingsToggleRow from "../SettingsToggleRow.svelte";
  import OneDriveRestoreModal from "./OneDriveRestoreModal.svelte";
  import OneDriveSyncWalkthroughModal from "./OneDriveSyncWalkthroughModal.svelte";

  const BROWSE_OPTION = "__browse__";

  let showRestoreModal = $state(false);
  let selectedFolders = $state<Record<string, boolean>>({});
  let mappedFolders = $state<Record<string, string>>({});
  let applyDefaultLibrary = $state(true);
  let applyAudioSetting = $state(true);
  let applyingSuggestions = $state(false);
  let nicknameDraft = $state("");

  const missingSet = $derived(new Set(onedriveStore.pendingSuggestions?.missingFolders ?? []));
  const sourceDefaultLibrary = $derived(
    onedriveStore.pendingSuggestions?.defaultLibraryPath?.trim() || null,
  );

  const resolvedDefaultLibraryTarget = $derived.by(() => {
    if (!sourceDefaultLibrary) return null;
    if (!missingSet.has(sourceDefaultLibrary)) {
      return (selectedFolders[sourceDefaultLibrary] ?? true) ? sourceDefaultLibrary : null;
    }
    const mapped = mappedFolders[sourceDefaultLibrary]?.trim() ?? "";
    return mapped || null;
  });

  $effect(() => {
    nicknameDraft = onedriveStore.machineNickname ?? "";
  });

  onMount(() => {
    if (
      onedriveStore.signedIn &&
      onedriveStore.lastBackupAtEpoch == null &&
      onedriveStore.snapshots.length === 0
    ) {
      void onedriveStore.listBackups(true);
    }
  });

  $effect(() => {
    const s = onedriveStore.pendingSuggestions;
    if (s) {
      const missing = new Set(s.missingFolders ?? []);
      const next: Record<string, boolean> = {};
      const nextMap: Record<string, string> = {};
      for (const f of s.folders) {
        next[f] = !missing.has(f);
        nextMap[f] = "";
      }
      selectedFolders = next;
      mappedFolders = nextMap;
      applyDefaultLibrary = Boolean(s.defaultLibraryPath?.trim());
      applyAudioSetting = Boolean(s.audioOutputBackend || s.audioOutputDeviceId);
    }
  });

  /** Date and time without seconds, in the user's locale. */
  function formatWhen(epochSeconds: number): string {
    return new Date(epochSeconds * 1000).toLocaleString(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    });
  }

  const lastBackupSummary = $derived.by(() => {
    const latestRemote = onedriveStore.snapshots[0];
    const epoch = onedriveStore.lastBackupAtEpoch ?? latestRemote?.createdAtEpoch ?? null;
    const sizeBytes = onedriveStore.lastBackupSizeBytes ?? latestRemote?.sizeBytes ?? null;
    if (!epoch) {
      return i18n.t("onedrive.backupNever");
    }
    const when = formatWhen(epoch);
    const size = sizeBytes != null ? formatFileSize(sizeBytes) : "";
    return size ? i18n.t("onedrive.backupLastSummary", { when, size }) : when;
  });

  const lastSyncSummary = $derived.by(() => {
    if (!onedriveStore.lastSyncAtEpoch) {
      return i18n.t("onedrive.syncNever");
    }
    return formatWhen(onedriveStore.lastSyncAtEpoch);
  });

  /** "Last sync: … · Up to date · 458 KB on OneDrive" on one line. */
  const syncStatusLine = $derived(
    [
      i18n.t("onedrive.syncLastLabel", { when: lastSyncSummary }),
      onedriveStore.pendingOpsCount > 0
        ? i18n.plural("onedrive.syncPending", onedriveStore.pendingOpsCount)
        : i18n.t("onedrive.syncUpToDate"),
      i18n.t("onedrive.syncStorageUsed", {
        size:
          onedriveStore.remoteBytesUsed > 0 ? formatFileSize(onedriveStore.remoteBytesUsed) : "0 B",
      }),
    ].join(" · "),
  );

  const progressPercent = $derived.by(() => {
    const p = onedriveStore.backupProgress;
    if (!p || p.phase !== "uploading" || p.totalBytes <= 0) return null;
    return Math.min(100, Math.round((p.uploadedBytes / p.totalBytes) * 100));
  });

  const progressLabel = $derived.by(() => {
    const p = onedriveStore.backupProgress;
    if (!p || p.phase === "snapshot") {
      return i18n.t("onedrive.backupProgressSnapshot");
    }
    if (progressPercent !== null) {
      return i18n.t("onedrive.backupProgressUploadingPct", {
        percent: String(progressPercent),
      });
    }
    return i18n.t("onedrive.backupProgressUploading");
  });

  async function handleFolderMatchChange(remoteFolder: string, select: HTMLSelectElement) {
    if (select.value === BROWSE_OPTION) {
      const chosen = await open({ directory: true, multiple: false });
      if (typeof chosen === "string" && chosen.trim()) {
        mappedFolders = { ...mappedFolders, [remoteFolder]: chosen };
      } else {
        select.value = mappedFolders[remoteFolder] ?? "";
      }
      return;
    }
    mappedFolders = { ...mappedFolders, [remoteFolder]: select.value };
  }

  async function saveNickname() {
    const next = nicknameDraft.trim();
    if (next === (onedriveStore.machineNickname ?? "")) return;
    await onedriveStore.setMachineNickname(next);
  }

  async function applySuggestions() {
    if (applyingSuggestions) return;
    applyingSuggestions = true;
    try {
      const missing = new Set(onedriveStore.pendingSuggestions?.missingFolders ?? []);
      const folders = new Set<string>();
      const mappings: Array<{ from: string; to: string }> = [];
      for (const [folder, checked] of Object.entries(selectedFolders)) {
        if (checked && !missing.has(folder)) {
          folders.add(folder);
        }
      }
      for (const [folder, target] of Object.entries(mappedFolders)) {
        if (missing.has(folder) && target.trim()) {
          mappings.push({ from: folder, to: target.trim() });
        }
      }
      const ok = await onedriveStore.applyRestoreSuggestions(
        [...folders],
        mappings,
        applyAudioSetting,
        applyDefaultLibrary ? resolvedDefaultLibraryTarget : null,
      );
      if (ok) {
        toastStore.show(i18n.t("onedrive.suggestionsAppliedToast"), "success");
      }
    } finally {
      applyingSuggestions = false;
    }
  }
</script>

<div class="flex flex-col gap-5">
  {#if !onedriveStore.signedIn}
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("onedrive.integrationDesc")}
    </p>
  {/if}

  <div>
    <div class="flex flex-col gap-3">
      <div class="flex items-center justify-between gap-4">
        {#if onedriveStore.signedIn}
          <!-- The dialog subtitle names the account when Microsoft shares it. -->
          <span class="text-xs text-brand-text-secondary leading-relaxed min-w-0">
            {#if !onedriveStore.displayName && !onedriveStore.email}
              {i18n.t("onedrive.accountPrivacyNote")}
            {/if}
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
            {onedriveStore.awaitingBrowserAuth
              ? i18n.t("onedrive.checkBrowserPrompt")
              : onedriveStore.busy
                ? i18n.t("onedrive.signingIn")
                : i18n.t("onedrive.notSignedIn")}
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

      {#if onedriveStore.signedIn && onedriveStore.awaitingBrowserAuth}
        <div class="flex items-center gap-2 text-xs text-brand-text-secondary" role="status">
          <LoaderCircle class="w-3.5 h-3.5 shrink-0 animate-spin text-brand-accent-text" />
          <span>{i18n.t("onedrive.checkBrowserPrompt")}</span>
        </div>
      {/if}

      {#if !onedriveStore.signedIn && !onedriveStore.clientConfigured}
        <p class="text-[11px] text-brand-text-secondary">
          {i18n.t("onedrive.notConfiguredHint")}
        </p>
      {/if}

      {#if onedriveStore.error || onedriveStore.syncError}
        <div
          class="flex items-start gap-1.5 text-xs text-brand-text-primary leading-relaxed"
          role="alert"
        >
          <WarningCircle
            class="w-4 h-4 shrink-0 mt-0.5 text-brand-accent-text"
            aria-hidden="true"
          />
          <div>
            <ErrorWithDetails
              failed={i18n.t(
                onedriveStore.error ? "onedrive.accountFailed" : "onedrive.syncFailed",
              )}
              error={onedriveStore.error ?? onedriveStore.syncError}
            />
          </div>
        </div>
      {/if}
    </div>
  </div>

  <div class="border-t border-brand-border/40 pt-5">
    <div class="flex flex-col gap-3">
      <SettingsToggleRow
        label={i18n.t("onedrive.autoBackupLabel")}
        hint={i18n.t("onedrive.autoBackupHint")}
        checked={onedriveStore.backupEnabled}
        disabled={!onedriveStore.signedIn || onedriveStore.backupBusy}
        onchange={(v) => onedriveStore.setBackupEnabled(v)}
      />

      <div class="flex items-center justify-between gap-4">
        <div class="flex flex-col gap-0.5 min-w-0">
          <label for="onedrive-machine-nickname" class="text-xs text-brand-text-primary">
            {i18n.t("onedrive.deviceNameLabel")}
          </label>
          <span id="onedrive-machine-nickname-hint" class="text-[11px] text-brand-text-secondary">
            {i18n.t("onedrive.deviceNameHint")}
          </span>
        </div>
        <input
          id="onedrive-machine-nickname"
          type="text"
          aria-describedby="onedrive-machine-nickname-hint"
          bind:value={nicknameDraft}
          onblur={saveNickname}
          onkeydown={(e) => {
            if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
          }}
          placeholder={i18n.t("onedrive.deviceNamePlaceholder")}
          class="w-56 max-w-full bg-brand-main border border-brand-border rounded-lg px-2.5 py-1 text-xs text-brand-text-primary placeholder:text-brand-text-secondary focus:outline-none focus:border-brand-accent"
        />
      </div>

      <div class="flex items-center justify-between gap-4 pt-1">
        <span class="text-xs text-brand-text-secondary">{lastBackupSummary}</span>
        <div class="flex items-center gap-2 shrink-0">
          <Button
            variant="ghost"
            size="sm"
            disabled={!onedriveStore.signedIn || onedriveStore.backupBusy}
            onclick={() => (showRestoreModal = true)}
          >
            {i18n.t("onedrive.restoreFromOneDrive")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={!onedriveStore.signedIn || onedriveStore.backupBusy}
            onclick={() => onedriveStore.backupNow()}
          >
            {onedriveStore.backupBusy ? i18n.t("onedrive.backingUp") : i18n.t("onedrive.backupNow")}
          </Button>
        </div>
      </div>

      {#if onedriveStore.backupBusy}
        <div class="flex flex-col gap-1.5 pt-1" role="status" aria-live="polite">
          <div class="flex items-center gap-2 text-xs text-brand-text-secondary">
            <LoaderCircle class="w-3.5 h-3.5 shrink-0 animate-spin text-brand-accent-text" />
            <span>{progressLabel}</span>
          </div>
          <div class="h-1.5 w-full overflow-hidden rounded-full bg-brand-surface-3">
            {#if progressPercent !== null}
              <div
                class="h-full rounded-full bg-brand-accent transition-[width] duration-200"
                style="width: {progressPercent}%"
              ></div>
            {:else}
              <div class="h-full w-1/3 animate-pulse rounded-full bg-brand-accent"></div>
            {/if}
          </div>
        </div>
      {/if}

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
              {onedriveStore.pendingSuggestions.sourceMachineName
                ? `${i18n.t("onedrive.suggestionsTitle")} (${onedriveStore.pendingSuggestions.sourceMachineName})`
                : i18n.t("onedrive.suggestionsTitle")}
            </span>
            <p class="text-[11px] text-brand-text-secondary">
              {i18n.t("onedrive.suggestionsHint")}
            </p>
          </div>
          {#snippet defaultLibraryBadge()}
            <span
              class="shrink-0 text-[10px] px-1.5 py-0.5 rounded bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium"
            >
              {i18n.t("settings.defaultLibraryLabel")}
            </span>
          {/snippet}
          {#each onedriveStore.pendingSuggestions.folders as folder (folder)}
            {const isDefault = $derived(folder === sourceDefaultLibrary)}
            {#if !missingSet.has(folder)}
              <div class="flex items-center justify-between gap-2">
                <Checkbox
                  checked={selectedFolders[folder] ?? true}
                  label={folder}
                  onchange={(checked) =>
                    (selectedFolders = { ...selectedFolders, [folder]: checked })}
                />
                {#if isDefault}
                  {@render defaultLibraryBadge()}
                {/if}
              </div>
            {:else}
              {const mapped = $derived(mappedFolders[folder] ?? "")}
              <div class="flex flex-wrap items-center justify-between gap-2 py-0.5">
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5 min-w-0">
                    <span class="text-xs text-brand-text-primary truncate" title={folder}>
                      {folder}
                    </span>
                    {#if isDefault}
                      {@render defaultLibraryBadge()}
                    {/if}
                  </div>
                  <div class="text-[11px] text-brand-text-secondary">
                    {i18n.t("onedrive.suggestionsMissingFolder")}
                  </div>
                </div>
                <Select
                  value={mapped}
                  onchange={(e) => handleFolderMatchChange(folder, e.currentTarget)}
                  class="shrink-0 max-w-56 truncate bg-brand-main border border-brand-border text-brand-text-primary text-xs rounded-lg px-2.5 py-1 focus:outline-none focus:border-brand-accent"
                >
                  <option value="">{i18n.t("onedrive.suggestionsSkipFolder")}</option>
                  {#each collectionStore.directories as dir (dir.path)}
                    <option value={dir.path}>{displayPath(dir.path)}</option>
                  {/each}
                  {#if mapped && !collectionStore.directories.some((d) => d.path === mapped)}
                    <option value={mapped}>{displayPath(mapped)}</option>
                  {/if}
                  <option value={BROWSE_OPTION}>
                    {i18n.t("onedrive.suggestionsBrowseFolder")}
                  </option>
                </Select>
              </div>
            {/if}
          {/each}
          {#if resolvedDefaultLibraryTarget}
            <Checkbox
              bind:checked={applyDefaultLibrary}
              label={i18n.t("onedrive.suggestionsDefaultLibraryLabel", {
                path: resolvedDefaultLibraryTarget,
              })}
            />
          {/if}
          {#if onedriveStore.pendingSuggestions.audioOutputBackend || onedriveStore.pendingSuggestions.audioOutputDeviceId}
            <Checkbox
              bind:checked={applyAudioSetting}
              label={i18n.t("onedrive.suggestionsAudioLabel")}
            />
          {/if}
          <div class="flex items-center gap-2 pt-1">
            <Button
              variant="primary"
              size="sm"
              disabled={applyingSuggestions}
              onclick={applySuggestions}
            >
              {#if applyingSuggestions}
                <LoaderCircle class="w-3.5 h-3.5 animate-spin" />
              {/if}
              {i18n.t("onedrive.applySuggestions")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={applyingSuggestions}
              onclick={() => onedriveStore.dismissRestoreSuggestions()}
            >
              {i18n.t("onedrive.dismissSuggestions")}
            </Button>
          </div>
        </div>
      {/if}

      {#if onedriveStore.backupError}
        <div
          class="flex items-start gap-1.5 text-xs text-brand-text-primary leading-relaxed"
          role="alert"
        >
          <WarningCircle
            class="w-4 h-4 shrink-0 mt-0.5 text-brand-accent-text"
            aria-hidden="true"
          />
          <div>
            <ErrorWithDetails
              failed={i18n.t(`onedrive.backupFailed.${onedriveStore.backupFailed}`)}
              error={onedriveStore.backupError}
            />
          </div>
        </div>
      {/if}
    </div>
  </div>

  <div class="border-t border-brand-border/40 pt-5">
    <div class="flex flex-col gap-4">
      <SettingsToggleRow
        label={i18n.t("onedrive.syncToggleLabel")}
        hint={i18n.t("onedrive.syncToggleHint")}
        checked={onedriveStore.syncEnabled}
        disabled={!onedriveStore.signedIn || onedriveStore.syncing || onedriveStore.paidSyncActive}
        onchange={(v) => onedriveStore.setSyncEnabled(v)}
      />

      {#if onedriveStore.paidSyncActive}
        <p class="text-xs text-brand-text-secondary">
          {i18n.t("onedrive.syncPaidActiveNotice")}
        </p>
      {:else if onedriveStore.signedIn && onedriveStore.syncEnabled}
        <div class="flex flex-wrap items-center justify-between gap-3">
          <span class="text-xs text-brand-text-secondary min-w-0">{syncStatusLine}</span>

          <Button
            variant="secondary"
            size="sm"
            disabled={onedriveStore.syncing}
            onclick={() => onedriveStore.syncNow()}
          >
            {#if onedriveStore.syncing}
              <LoaderCircle class="w-3.5 h-3.5 animate-spin" />
              {i18n.t("onedrive.syncingBtn")}
            {:else}
              {i18n.t("onedrive.syncNowBtn")}
            {/if}
          </Button>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-3">
          <p class="text-xs text-brand-text-secondary leading-relaxed min-w-0">
            {i18n.t("onedrive.syncSourceNote")}
          </p>
          <Button
            variant="ghost"
            size="sm"
            onclick={() => onedriveStore.openSyncWalkthrough()}
            class="shrink-0"
          >
            {i18n.t("onedrive.walkthroughOpenBtn")}
          </Button>
        </div>
      {/if}
    </div>
  </div>
</div>

{#if showRestoreModal}
  <OneDriveRestoreModal onClose={() => (showRestoreModal = false)} />
{/if}

{#if onedriveStore.showSyncWalkthrough}
  <OneDriveSyncWalkthroughModal onClose={() => onedriveStore.dismissSyncWalkthrough()} />
{/if}
