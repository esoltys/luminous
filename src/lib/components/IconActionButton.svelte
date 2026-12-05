<!--
  @component
  A square, icon-only button for toolbars and row actions. `title` is required: it is the button's accessible name and its tooltip, since there is no visible text.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    onclick: (e: MouseEvent) => void;
    disabled?: boolean;
    title: string;
    icon: Snippet;
    class?: string;
    buttonEl?: HTMLButtonElement;
  }

  let {
    onclick,
    disabled = false,
    title,
    icon,
    class: extraClass = "",
    buttonEl = $bindable(),
  }: Props = $props();
</script>

<button
  bind:this={buttonEl}
  {onclick}
  {disabled}
  {title}
  class="flex items-center justify-center w-10 h-10 rounded-full bg-brand-sidebar hover:bg-brand-main border border-brand-border/60 text-brand-text-primary transition-colors disabled:opacity-50 disabled:cursor-not-allowed shadow-xs cursor-pointer {extraClass}"
>
  {@render icon()}
</button>
