<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";

  interface Props {
    size?: "lg" | "2xl";
  }

  let { size = "lg" }: Props = $props();

  // The mark is drawn smaller than its button, leaving breathing room around it.
  const sizes = {
    lg: { button: "w-16 h-16", mark: "w-12 h-12" },
    "2xl": { button: "w-28 h-28", mark: "w-20 h-20" },
  };
</script>

<button
  type="button"
  onclick={() => navigationStore.openSupport()}
  aria-current={navigationStore.activeTab === "support" ? "page" : undefined}
  class="{sizes[size]
    .button} flex items-center justify-center rounded-full bg-transparent border-none p-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent aria-[current=page]:ring-2 aria-[current=page]:ring-brand-accent"
  title={i18n.t("support.title")}
  aria-label={i18n.t("support.title")}
>
  <img src="app-icon.svg" alt="" class="{sizes[size].mark} select-none" draggable="false" />
</button>
