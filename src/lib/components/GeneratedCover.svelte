<!--
  The art shown where an album, song or radio station has no cover image (#3239): a bokeh
  picture drawn from `seed`, so the same item always looks the same. A radio station keeps a
  broadcast icon on top so it still reads as a station. Fills its parent; nothing is stored.
-->
<script lang="ts">
  import { BroadcastIcon as Broadcast } from "phosphor-svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { isLightColor } from "../utils/colorUtils";
  import { bokehBackground } from "../utils/bokehArt";

  interface Props {
    /** The item's identity (album key, station id); the same seed gives the same art. */
    seed: string;
    /** Show a broadcast icon over the art (radio stations). */
    radio?: boolean;
    /** Turn slowly, like a record (the spinning player-bar cover). */
    spin?: boolean;
    class?: string;
  }

  let { seed, radio = false, spin = false, class: className = "" }: Props = $props();

  let light = $derived(isLightColor(themeStore.resolvedColors["bg-main"]));
  let background = $derived(bokehBackground(seed, light));
</script>

<div
  data-testid={radio ? "cover-broadcast-fallback" : "cover-generated-fallback"}
  class="w-full h-full flex items-center justify-center {className} {spin ? 'animate-spin' : ''}"
  style:background-image={background}
  style:animation-duration={spin ? "6s" : undefined}
>
  {#if radio}
    <Broadcast class="w-1/3 h-1/3 text-white/80 drop-shadow" />
  {/if}
</div>
