<script lang="ts">
  import { HeartIcon as Heart } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import CornerFlag, { type CornerFlagSize } from "./CornerFlag.svelte";

  interface Props {
    size?: CornerFlagSize;
    class?: string;
  }

  let { size = "md", class: customClass = "" }: Props = $props();
</script>

<CornerFlag
  {size}
  title={i18n.t("rating.favoriteTooltip")}
  data-testid="favourite-corner-flag"
  class={customClass}
>
  {#snippet icon(iconClass)}
    <Heart weight="fill" class={iconClass} />
  {/snippet}
</CornerFlag>
