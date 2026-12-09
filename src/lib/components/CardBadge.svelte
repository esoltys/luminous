<!--
  @component
  Small corner badge pill overlaid at the top-end of a card (e.g. PlaylistCard's Smart and File badges).
  Positions itself relative to the nearest positioned ancestor.
-->
<script lang="ts">
  import type { Component } from "svelte";

  interface Props {
    icon: Component<{ class?: string }>;
    label: string;
    title?: string;
    /** Background/text color classes — defaults to the generic accent pill when omitted. */
    colorClass?: string;
  }

  let {
    icon: Icon,
    label,
    title,
    colorClass = "bg-brand-accent text-brand-accent-contrast",
  }: Props = $props();
</script>

<div
  class="label-small absolute top-2 end-2 z-10 flex items-center gap-1 px-2 py-0.5 rounded-full {colorClass} shadow-lg select-none"
  {title}
>
  <Icon class="w-2.5 h-2.5" />
  {label}
</div>
