<!--
  @component
  Tells Microsoft Store users on Settings → UI themes that the add-ons now live on Supporting
  Luminous. Only the Store build ever sold them, so no other build shows it. Temporary (#3389).
-->
<script lang="ts">
  import { onMount } from "svelte";
  import Close from "./XIcon.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { updaterStore } from "../stores/updater.svelte";
  import { addonsMovedNoticeDone, retireAddonsMovedNotice } from "../utils/addonsMovedNotice";
  import IconActionButton from "./IconActionButton.svelte";
  import LinkButton from "./LinkButton.svelte";

  // Hidden until the saved answer arrives, so a retired notice never flashes.
  let done = $state(true);

  onMount(() => {
    addonsMovedNoticeDone()
      .then((saved) => (done = saved))
      .catch((e) => console.error("Failed to read the add-ons notice setting:", e));
  });

  function dismiss() {
    done = true;
    retireAddonsMovedNotice();
  }
</script>

{#if updaterStore.isStoreInstall && !done}
  <div class="flex items-start gap-2 rounded-lg border border-brand-border px-3 py-2">
    <p class="min-w-0 flex-1 self-center text-xs leading-relaxed text-brand-text-secondary">
      {i18n.t("support.addonsMoved")}
      <LinkButton tone="accent" onclick={() => navigationStore.openSupport("addons")}>
        {i18n.t("support.addonsMovedOpen")}
      </LinkButton>
    </p>
    <IconActionButton variant="ghost" title={i18n.t("common.dismiss")} onclick={dismiss}>
      {#snippet icon()}<Close class="w-4 h-4" />{/snippet}
    </IconActionButton>
  </div>
{/if}
