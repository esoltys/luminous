<!--
  @component
  The app's standard text field. `size` sets its scale and `surface` matches the background it sits on (main view or sidebar). It owns the focus border, disabled look, and optional `leading`/`trailing` icon or action slots.
-->
<script lang="ts" module>
  export type InputSize = "md" | "sm";
  export type InputSurface = "main" | "sidebar";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLInputAttributes } from "svelte/elements";

  type RestProps = Omit<
    HTMLInputAttributes,
    "value" | "type" | "size" | "class" | "style" | "files"
  >;

  interface Props extends RestProps {
    value?: string | number | null;
    type?: string;
    size?: InputSize;
    surface?: InputSurface;
    /** Rounds the field fully, matching the rounded-full buttons in compact toolbars. */
    pill?: boolean;
    autofocus?: boolean;
    /** Optional decorative icon placed at the inline-start edge inside the field. */
    leading?: Snippet;
    /** Optional icon or interactive button placed at the inline-end edge inside the field. */
    trailing?: Snippet;
    class?: string;
    style?: string;
  }

  let {
    value = $bindable(""),
    type = "text",
    disabled = false,
    size = "md",
    surface = "main",
    pill = false,
    autofocus = false,
    leading,
    trailing,
    class: className = "",
    style,
    ...rest
  }: Props = $props();

  let inputEl: HTMLInputElement | undefined = $state();

  $effect(() => {
    if (autofocus && inputEl) {
      inputEl.focus();
    }
  });

  const blockClasses: Record<InputSize, string> = {
    md: "py-2 text-sm font-medium",
    sm: "py-1.5 text-xs",
  };

  const radiusClasses: Record<InputSize, string> = {
    md: "rounded-xl",
    sm: "rounded-lg",
  };

  const surfaceClasses: Record<InputSurface, string> = {
    main: "bg-brand-main",
    sidebar: "bg-brand-sidebar",
  };

  let padStart = $derived(
    leading ? (size === "md" ? "ps-9" : "ps-8") : size === "md" ? "ps-3.5" : "ps-2.5",
  );
  let padEnd = $derived(
    trailing ? (size === "md" ? "pe-9" : "pe-8") : size === "md" ? "pe-3.5" : "pe-2.5",
  );

  let inputClasses = $derived(
    `border border-brand-border text-brand-text-primary placeholder:text-brand-text-secondary outline-none focus:border-brand-accent disabled:opacity-50 disabled:cursor-not-allowed transition-colors ${
      pill ? "rounded-full" : radiusClasses[size]
    } ${surfaceClasses[surface]} ${blockClasses[size]} ${padStart} ${padEnd}`,
  );
</script>

{#snippet field(extraClass: string, inlineStyle?: string)}
  <!-- svelte-ignore a11y_autofocus — off unless a caller opts in, e.g. a dialog's first field -->
  <input
    bind:this={inputEl}
    {type}
    bind:value
    {disabled}
    {autofocus}
    {...rest}
    style={inlineStyle}
    class="{inputClasses} {extraClass}"
  />
{/snippet}

{#if leading || trailing}
  <div class="relative {className}" {style}>
    {#if leading}
      <div
        class="pointer-events-none absolute {size === 'md'
          ? 'start-3'
          : 'start-2.5'} top-1/2 -translate-y-1/2 flex items-center text-brand-text-secondary"
      >
        {@render leading()}
      </div>
    {/if}
    {@render field("w-full")}
    {#if trailing}
      <div
        class="absolute {size === 'md'
          ? 'end-2.5'
          : 'end-2'} top-1/2 -translate-y-1/2 flex items-center text-brand-text-secondary"
      >
        {@render trailing()}
      </div>
    {/if}
  </div>
{:else}
  {@render field(className, style)}
{/if}
