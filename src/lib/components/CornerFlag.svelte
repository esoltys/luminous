<!--
  @component
  Diagonal top-end corner flag overlay with an icon snippet.
  Mirrors automatically in RTL layouts.
-->
<script lang="ts" module>
  export type CornerFlagSize = "xs" | "sm" | "md" | "lg";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    size?: CornerFlagSize;
    icon: Snippet<[string]>;
    class?: string;
    "data-testid"?: string;
  }

  let {
    title,
    size = "md",
    icon,
    class: customClass = "",
    "data-testid": testId,
  }: Props = $props();

  const sizeClasses: Record<CornerFlagSize, { wrapper: string; icon: string }> = {
    xs: { wrapper: "w-5 h-5", icon: "w-2 h-2 top-0.5 end-0.5" },
    sm: { wrapper: "w-6 h-6", icon: "w-2.5 h-2.5 top-0.5 end-0.5" },
    md: { wrapper: "w-10 h-10", icon: "w-4 h-4 top-1 end-1" },
    lg: { wrapper: "w-12 h-12", icon: "w-4.5 h-4.5 top-1.5 end-1.5" },
  };

  let currentSize = $derived(sizeClasses[size]);
</script>

<div
  class="absolute top-0 end-0 z-10 pointer-events-none drop-shadow-sm {currentSize.wrapper} {customClass}"
  role="img"
  {title}
  aria-label={title}
  data-testid={testId}
>
  <svg
    class="w-full h-full rtl:-scale-x-100"
    viewBox="0 0 100 100"
    preserveAspectRatio="none"
    aria-hidden="true"
  >
    <polygon points="0,0 100,0 100,100" class="fill-brand-accent" />
  </svg>
  {@render icon(`absolute ${currentSize.icon} text-brand-accent-contrast`)}
</div>
