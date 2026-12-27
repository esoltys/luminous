<script lang="ts">
  import { onMount } from "svelte";
  import { Gift } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { supporterContentStore } from "../stores/supporterContent.svelte";

  interface Props {
    size?: "lg" | "2xl";
    /** Shows a gift box for unseen supporter content. Only the top bar's icon carries it. */
    marker?: boolean;
  }

  let { size = "lg", marker = false }: Props = $props();

  let marked = $derived(marker && supporterContentStore.hasNew);

  // The mark is drawn smaller than its button, leaving breathing room around it.
  const sizes = {
    lg: { button: "w-16 h-16", mark: "w-12 h-12" },
    "2xl": { button: "w-28 h-28", mark: "w-20 h-20" },
  };

  // The gift box is only drawn, so the button's name has to say it too.
  let label = $derived(
    marked ? `${i18n.t("support.title")} (${i18n.t("support.new")})` : i18n.t("support.title"),
  );

  onMount(() => {
    void supporterContentStore.load();
  });

  $effect(() => supporterContentStore.recordFirstVersions());
</script>

<button
  type="button"
  onclick={() => navigationStore.openSupport()}
  aria-current={navigationStore.activeTab === "support" ? "page" : undefined}
  class="{sizes[size]
    .button} relative flex items-center justify-center rounded-full bg-transparent border-none p-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent aria-[current=page]:ring-2 aria-[current=page]:ring-brand-accent"
  title={label}
  aria-label={label}
>
  <img src="app-icon.svg" alt="" class="{sizes[size].mark} select-none" draggable="false" />
  {#if marked}
    <!-- Bottom right and clear of the mark, in a shape the mark doesn't use, on a patch of the top bar's color, so it can't
         read as part of it. -->
    <span
      class="absolute -end-1 -bottom-1 rounded-full bg-brand-sidebar p-0.5 text-brand-text-primary"
      data-new-marker
      aria-hidden="true"
    >
      <Gift class="h-5 w-5" weight="fill" />
    </span>
  {/if}
</button>
