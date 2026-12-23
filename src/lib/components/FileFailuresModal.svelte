<!--
  @component
  Lists the files an operation couldn't handle, each with why. Open while
  `failureListStore.shown` is set.
-->
<script lang="ts">
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import { failureListStore } from "../stores/failureList.svelte";
  import { i18n } from "../stores/i18n.svelte";

  const shown = $derived(failureListStore.shown);

  /** Every file with its raw error, for a bug report. */
  function copyList() {
    const lines = shown?.failures.map((f) => `${f.path}: ${f.message}`) ?? [];
    void navigator.clipboard.writeText(lines.join("\n"));
  }
</script>

{#if shown}
  <Modal
    title={shown.title}
    subtitle={i18n.plural("organizer.filesCount", shown.failures.length)}
    onClose={() => (failureListStore.shown = null)}
    closeOnBackdropClick
  >
    <ul class="flex-1 min-h-0 overflow-y-auto divide-y divide-brand-border px-6 select-text">
      <!-- Unkeyed: one path can fail twice, once removed and once written. -->
      {#each shown.failures as failure}
        <li class="py-3 flex flex-col gap-0.5">
          <span class="text-sm font-medium text-brand-text-primary break-all">
            {failure.label || failure.path}
          </span>
          {#if failure.label && failure.label !== failure.path}
            <span class="text-xs text-brand-text-secondary break-all">{failure.path}</span>
          {/if}
          <span class="text-xs text-brand-text-primary">{i18n.t(failure.reasonKey)}</span>
        </li>
      {/each}
    </ul>
    <div class="flex justify-end px-6 py-4">
      <Button size="sm" onclick={copyList}>{i18n.t("common.copyList")}</Button>
    </div>
  </Modal>
{/if}
