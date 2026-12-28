<!--
  @component
  Lists OneDrive library backup snapshots (date, app version, size) and lets
  the user stage one for restore, refusing snapshots from newer schemas.
-->
<script lang="ts">
  import { formatDayAndTime } from "../../utils/formats";
  import { onMount } from "svelte";
  import {
    CircleNotchIcon as LoaderCircle,
    WarningCircleIcon as WarningCircle,
  } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import { onedriveStore, type BackupSnapshotInfo } from "../../stores/onedrive.svelte";
  import { formatFileSize } from "../../utils/formatters";
  import Button from "../Button.svelte";
  import Modal from "../Modal.svelte";

  let { onClose }: { onClose: () => void } = $props();

  onMount(() => {
    onedriveStore.listBackups();
  });

  function formatDate(snap: BackupSnapshotInfo): string {
    if (snap.createdAtEpoch) {
      return formatDayAndTime(new Date(snap.createdAtEpoch * 1000));
    }
    if (snap.createdAtIso) {
      const parsed = Date.parse(snap.createdAtIso);
      if (!Number.isNaN(parsed)) return formatDayAndTime(new Date(parsed));
    }
    return snap.fileName;
  }

  async function handleRestore(snap: BackupSnapshotInfo) {
    const ok = await onedriveStore.restoreBackup(snap.itemId);
    if (ok) {
      onClose();
    }
  }

  const restorePercent = $derived.by(() => {
    const p = onedriveStore.restoreProgress;
    if (!p) return null;
    if (p.phase === "verifying") return 100;
    if (p.totalBytes <= 0) return null;
    return Math.min(100, Math.round((p.downloadedBytes / p.totalBytes) * 100));
  });

  const restoreLabel = $derived.by(() => {
    const p = onedriveStore.restoreProgress;
    if (p?.phase === "verifying") {
      return i18n.t("onedrive.restoreProgressVerifying");
    }
    if (restorePercent !== null) {
      return i18n.t("onedrive.restoreProgressDownloadingPct", {
        percent: String(restorePercent),
      });
    }
    return i18n.t("onedrive.restoreProgressDownloading");
  });
</script>

<Modal
  {onClose}
  size="lg"
  title={i18n.t("onedrive.restoreModalTitle")}
  subtitle={i18n.t("onedrive.restoreModalSubtitle")}
>
  <div class="p-6 flex flex-col gap-4 overflow-y-auto min-h-0 flex-1">
    {#if onedriveStore.backupError}
      <div
        class="flex items-start gap-1.5 text-xs text-brand-text-primary leading-relaxed"
        role="alert"
      >
        <WarningCircle class="w-4 h-4 shrink-0 mt-0.5 text-brand-accent-text" aria-hidden="true" />
        <ErrorWithDetails
          failed={i18n.t(`onedrive.backupFailed.${onedriveStore.backupFailed}`)}
          error={onedriveStore.backupError}
        />
      </div>
    {/if}

    {#if onedriveStore.restoringId !== null}
      <div class="flex flex-col gap-1.5" role="status" aria-live="polite">
        <div class="flex items-center gap-2 text-xs text-brand-text-secondary">
          <LoaderCircle class="w-3.5 h-3.5 shrink-0 animate-spin text-brand-accent-text" />
          <span>
            {onedriveStore.awaitingBrowserAuth
              ? i18n.t("onedrive.checkBrowserPrompt")
              : restoreLabel}
          </span>
        </div>
        <div class="h-1.5 w-full overflow-hidden rounded-full bg-brand-surface-3">
          {#if restorePercent !== null}
            <div
              class="h-full rounded-full bg-brand-accent transition-[width] duration-200"
              style="width: {restorePercent}%"
            ></div>
          {:else}
            <div class="h-full w-1/3 animate-pulse rounded-full bg-brand-accent"></div>
          {/if}
        </div>
      </div>
    {/if}

    {#if onedriveStore.loadingSnapshots}
      <div class="flex items-center gap-2 text-xs text-brand-text-secondary py-2">
        <LoaderCircle class="w-4 h-4 shrink-0 animate-spin text-brand-accent-text" />
        <span>
          {onedriveStore.awaitingBrowserAuth
            ? i18n.t("onedrive.checkBrowserPrompt")
            : i18n.t("onedrive.loadingBackups")}
        </span>
      </div>
    {:else if onedriveStore.snapshots.length === 0}
      <p class="text-xs text-brand-text-secondary py-4">
        {i18n.t("onedrive.noBackupsFound")}
      </p>
    {:else}
      <ul
        class="flex flex-col divide-y divide-brand-border/60 rounded-lg border border-brand-border/60"
      >
        {#each onedriveStore.snapshots as snap (snap.itemId)}
          <li class="flex items-center justify-between gap-4 px-3.5 py-3">
            <div class="flex flex-col gap-0.5 min-w-0">
              <span class="text-sm font-medium text-brand-text-primary truncate">
                {formatDate(snap)}
              </span>
              <span class="text-xs text-brand-text-secondary">
                {snap.appVersion ? `v${snap.appVersion} · ` : ""}{formatFileSize(
                  snap.sizeBytes,
                )}{snap.machineName ? ` · ${snap.machineName}` : ""}
              </span>
              {#if !snap.compatible}
                <span class="text-[11px] text-brand-accent-text">
                  {i18n.t("onedrive.newerSchemaWarning")}
                </span>
              {/if}
            </div>
            <Button
              variant="secondary"
              size="sm"
              disabled={!snap.compatible || onedriveStore.restoringId !== null}
              onclick={() => handleRestore(snap)}
              class="shrink-0"
            >
              {onedriveStore.restoringId === snap.itemId
                ? i18n.t("onedrive.restoring")
                : i18n.t("onedrive.restoreBtn")}
            </Button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>
