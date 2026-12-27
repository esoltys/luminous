<!--
  @component
  Supporting Luminous, opened from the app icon: the pay-what-you-want card, then the Microsoft
  Store add-ons, which show nothing in builds that can't sell them.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { supporterContentStore } from "../stores/supporterContent.svelte";
  import { retireAddonsMovedNotice } from "../utils/addonsMovedNotice";
  import AddonThemesSection from "./AddonThemesSection.svelte";
  import SupportCard from "./SupportCard.svelte";

  let addons = $state<HTMLElement>();

  onMount(() => {
    retireAddonsMovedNotice();
    void supporterContentStore.load();
  });

  // Whatever arrives while the view is open has been seen too.
  $effect(() => supporterContentStore.markSeen());

  $effect(() => {
    if (addons && navigationStore.consumeSupportTarget("addons")) {
      addons.scrollIntoView({ block: "start" });
    }
  });
</script>

<div class="@container h-full overflow-y-auto bg-brand-main">
  <div class="mx-auto max-w-3xl space-y-6 p-4 pb-dock @md:p-8 @md:pb-dock">
    <h1 class="text-2xl font-bold text-brand-text-primary">{i18n.t("support.title")}</h1>
    <SupportCard />
    <div bind:this={addons}>
      <AddonThemesSection />
    </div>
  </div>
</div>
