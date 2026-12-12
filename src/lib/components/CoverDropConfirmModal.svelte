<!--
  @component
  Asks whether an image dropped on a card is meant to become its cover art (#2748). Shown for every
  drop, so an accidental one never changes art: nothing is written until the user confirms, and
  Cancel has the initial focus. Mounted once in `AppShell`; state lives in `openerStore`.
-->
<script lang="ts">
  import { openerStore } from "../stores/opener.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { resolveArtUrl } from "../types";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";

  const pending = $derived(openerStore.pendingCoverDrop);
  // The dropped file is read through the same local-file route as folder art.
  const previewUrl = $derived(pending ? resolveArtUrl(pending.path, true) : null);
  const name = $derived(pending?.drop.label ?? "");

  // Modal leaves focus on a child that took it, so Enter can't confirm a drop by accident.
  $effect(() => {
    if (pending) document.querySelector<HTMLElement>("[data-cover-drop-cancel]")?.focus();
  });
</script>

{#if pending}
  <Modal
    title={pending.hasCustom
      ? i18n.t("coverArt.replaceTitle", {}, "Replace cover art?")
      : i18n.t("coverArt.setTitle", {}, "Set cover art?")}
    onClose={() => openerStore.cancelCoverDrop()}
    size="sm"
  >
    <div class="p-6 flex flex-col items-center gap-4">
      {#if previewUrl}
        <img
          src={previewUrl}
          alt=""
          class="w-40 h-40 object-cover rounded-lg bg-brand-main"
          data-testid="cover-drop-preview"
        />
      {/if}
      <p class="text-sm text-brand-text-secondary text-balance text-center">
        {pending.hasCustom
          ? i18n.t(
              "coverArt.replaceMessage",
              { name },
              `Replace the custom cover art for ${name} with this image?`,
            )
          : i18n.t("coverArt.setMessage", { name }, `Use this image as the cover art for ${name}?`)}
      </p>
    </div>

    <div
      class="flex items-center justify-end gap-3 px-6 py-4 border-t border-brand-border bg-brand-main"
    >
      <Button
        onclick={() => openerStore.cancelCoverDrop()}
        variant="secondary"
        size="sm"
        data-cover-drop-cancel
      >
        {i18n.t("common.cancel", {}, "Cancel")}
      </Button>
      <Button onclick={() => void openerStore.confirmCoverDrop()} variant="primary" size="sm">
        {pending.hasCustom
          ? i18n.t("coverArt.replaceConfirm", {}, "Replace")
          : i18n.t("coverArt.setConfirm", {}, "Use image")}
      </Button>
    </div>
  </Modal>
{/if}
