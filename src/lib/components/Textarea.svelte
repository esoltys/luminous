<!--
  @component
  The app's standard multi-line text field. Mirrors `Input`'s `size` and `surface` props, with optional `mono` typography and `resize` control.
-->
<script lang="ts" module>
  export type TextareaResize = "none" | "y" | "both";
</script>

<script lang="ts">
  import type { HTMLTextareaAttributes } from "svelte/elements";
  import type { InputSize, InputSurface } from "./Input.svelte";

  type RestProps = Omit<HTMLTextareaAttributes, "value" | "class" | "style" | "rows">;

  interface Props extends RestProps {
    value?: string | null;
    size?: InputSize;
    surface?: InputSurface;
    rows?: number;
    mono?: boolean;
    resize?: TextareaResize;
    autofocus?: boolean;
    class?: string;
    style?: string;
  }

  let {
    value = $bindable(""),
    disabled = false,
    size = "md",
    surface = "main",
    rows,
    mono = false,
    resize = "none",
    autofocus = false,
    class: className = "",
    style,
    ...rest
  }: Props = $props();

  let textareaEl: HTMLTextAreaElement | undefined = $state();

  $effect(() => {
    if (autofocus && textareaEl) {
      textareaEl.focus();
    }
  });

  const sizeClasses: Record<InputSize, string> = {
    md: "px-3.5 py-2 text-sm rounded-xl",
    sm: "px-2.5 py-1.5 text-xs rounded-lg",
  };

  const surfaceClasses: Record<InputSurface, string> = {
    main: "bg-brand-main",
    sidebar: "bg-brand-sidebar",
  };

  const resizeClasses: Record<TextareaResize, string> = {
    none: "resize-none",
    y: "resize-y",
    both: "resize",
  };
</script>

<!-- svelte-ignore a11y_autofocus — off unless a caller opts in -->
<textarea
  bind:this={textareaEl}
  bind:value
  {rows}
  {disabled}
  {autofocus}
  {...rest}
  {style}
  class="border border-brand-border text-brand-text-primary placeholder:text-brand-text-secondary outline-none focus:border-brand-accent disabled:opacity-50 disabled:cursor-not-allowed transition-colors {surfaceClasses[
    surface
  ]} {sizeClasses[size]} {resizeClasses[resize]} {mono ? 'font-mono' : ''} {className}"></textarea>
