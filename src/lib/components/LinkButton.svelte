<!--
  @component
  A button styled as an inline or standalone text link. `tone` selects its visual role:
  `plain` (default, inherits text colour and turns accent on hover), `accent` (always accent-text),
  or `muted` (secondary text, always underlined). Optional `icon` renders alongside the label.
  `inline` drops the vertical padding for a link set inside running text, so it doesn't stretch its line.
-->
<script lang="ts" module>
  export type LinkButtonTone = "plain" | "accent" | "muted";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLButtonAttributes, "type" | "children" | "onclick" | "class"> {
    onclick: (e: MouseEvent) => void;
    tone?: LinkButtonTone;
    icon?: Snippet;
    iconPosition?: "start" | "end";
    inline?: boolean;
    title?: string;
    class?: string;
    children: Snippet;
  }

  let {
    onclick,
    tone = "plain",
    icon,
    iconPosition = "start",
    inline = false,
    title,
    class: className = "",
    children,
    ...rest
  }: Props = $props();

  const toneClasses: Record<LinkButtonTone, string> = {
    plain: "hover:underline hover:text-brand-accent-text",
    accent: "text-brand-accent-text hover:text-brand-accent-text-hover hover:underline",
    muted: "text-brand-text-secondary underline hover:text-brand-accent-text",
  };
</script>

<button
  type="button"
  {onclick}
  {title}
  {...rest}
  class="text-start {inline
    ? ''
    : 'py-1'} underline-offset-2 transition-colors max-w-full disabled:opacity-40 disabled:hover:no-underline disabled:cursor-not-allowed {icon
    ? 'inline-flex items-center gap-1'
    : ''} {toneClasses[tone]} {className}"
>
  {#if icon && iconPosition === "start"}
    {@render icon()}
  {/if}
  {@render children()}
  {#if icon && iconPosition === "end"}
    {@render icon()}
  {/if}
</button>
