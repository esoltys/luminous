<!--
  @component
  Lists the files a device sync couldn't write or remove, each with why.
  Open while `devicesStore.shownFailures` is set; "Show failed songs" on the
  sync's notification sets it.
-->
<script lang="ts">
  import Modal from "../Modal.svelte";
  import Button from "../Button.svelte";
  import { devicesStore } from "../../stores/devices.svelte";
  import { songLabel } from "../../utils/devices";
  import { i18n } from "../../stores/i18n.svelte";
  import type { SyncFailure } from "../../types";

  const shown = $derived(devicesStore.shownFailures);

  /** The song, or the file for what isn't a song (a playlist, a removal). */
  function label({ song, path }: SyncFailure): string {
    return songLabel(song) || path;
  }

  /** Every file with its raw error, for a bug report. */
  function copyList() {
    const lines = shown?.failures.map((f) => `${f.path}: ${f.message}`) ?? [];
    void navigator.clipboard.writeText(lines.join("\n"));
  }
</script>

{#if shown}
  <Modal
    title={i18n.t("devices.failedSongsTitle", { device: shown.device })}
    onClose={() => (devicesStore.shownFailures = null)}
    closeOnBackdropClick
  >
    <ul class="flex-1 min-h-0 overflow-y-auto divide-y divide-brand-border px-6">
      <!-- Unkeyed: one path can fail twice, once removed and once written. -->
      {#each shown.failures as failure}
        <li class="py-3 flex flex-col gap-0.5">
          <span class="text-sm font-medium text-brand-text-primary">{label(failure)}</span>
          {#if label(failure) !== failure.path}
            <span class="text-xs text-brand-text-secondary break-all">{failure.path}</span>
          {/if}
          <span class="text-xs text-brand-text-primary">
            {i18n.t(`devices.syncReason.${failure.reason}`)}
          </span>
        </li>
      {/each}
    </ul>
    <div class="flex justify-end px-6 py-4">
      <Button size="sm" onclick={copyList}>{i18n.t("devices.copyFailedSongs")}</Button>
    </div>
  </Modal>
{/if}
