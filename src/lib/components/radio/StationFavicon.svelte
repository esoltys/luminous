<script lang="ts">
  import GeneratedCover from "../GeneratedCover.svelte";
  import { resolveArtUrl } from "../../types";
  import { isArtTooLowResolution } from "../../utils/covers";

  let {
    favicon,
    seed,
    sizeClass = "w-8 h-8",
  }: { favicon?: string | null; seed: string; sizeClass?: string } = $props();

  let failed = $state(false);
  const url = $derived(resolveArtUrl(favicon ?? ""));

  $effect(() => {
    void favicon;
    failed = false;
  });
</script>

<div
  class="{sizeClass} flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden"
>
  {#if url && !failed}
    <img
      src={url}
      alt=""
      loading="lazy"
      onload={(e) => {
        if (isArtTooLowResolution(e.currentTarget as HTMLImageElement)) failed = true;
      }}
      onerror={() => {
        failed = true;
      }}
      class="w-full h-full object-contain"
    />
  {:else}
    <GeneratedCover {seed} radio />
  {/if}
</div>
