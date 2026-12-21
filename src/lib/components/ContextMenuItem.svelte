<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { CheckIcon } from "phosphor-svelte";

  interface Props extends Omit<
    HTMLButtonAttributes,
    "class" | "role" | "children" | "onclick" | "onmouseenter" | "disabled" | "title"
  > {
    /** Leading glyph. Leave out for a label-only row, or use `leading` for richer content. */
    icon?: Component<{ class?: string }>;
    /** Replaces the icon with other leading content (e.g. a thumbnail). */
    leading?: Snippet;
    label: string;
    onclick: () => void;
    onmouseenter?: () => void;
    /** Highlights the item as the menu's primary action (e.g. Play). */
    accent?: boolean;
    /** Highlights the item as a destructive action (e.g. Remove/Delete). */
    destructive?: boolean;
    disabled?: boolean;
    title?: string;
    /** The item is what Enter or double-click on the row does: bold, with an Enter hint. */
    isDefault?: boolean;
    /** Keyboard shortcut shown at the row's right edge, e.g. "Ctrl+M". Display only; an `isDefault` row shows its Enter hint instead. */
    shortcut?: string;
    /** Content at the row's end, before the check mark: a badge, a count, a size. */
    trailing?: Snippet;
    /**
     * Makes the row a checkable item (`menuitemcheckbox`, or `menuitemradio` with `radio`): it
     * sets `aria-checked` and shows a check mark when true. Leave undefined for a plain action.
     */
    checked?: boolean;
    /** With `checked`: one choice among several rather than an on/off toggle. */
    radio?: boolean;
    /** Truncate a long label with an ellipsis instead of wrapping (set `title` to show it whole). */
    truncate?: boolean;
  }

  let {
    icon: Icon,
    label,
    onclick,
    onmouseenter,
    accent = false,
    destructive = false,
    disabled = false,
    title,
    isDefault = false,
    shortcut,
    leading,
    trailing,
    checked,
    radio = false,
    truncate = false,
    ...rest
  }: Props = $props();

  const role = $derived(
    checked === undefined ? "menuitem" : radio ? "menuitemradio" : "menuitemcheckbox",
  );
</script>

<button
  {...rest}
  type="button"
  onclick={disabled ? undefined : onclick}
  {onmouseenter}
  {disabled}
  {title}
  class="w-full text-start px-3 py-1.5 flex items-center gap-2.5 transition-colors focus:outline-none {disabled
    ? 'opacity-40 cursor-not-allowed text-brand-text-secondary'
    : destructive
      ? 'hover:bg-brand-text-primary/15 hover:text-brand-text-primary focus:bg-brand-text-primary/15 focus:text-brand-text-primary text-brand-text-primary'
      : accent
        ? 'hover:bg-brand-accent/15 hover:text-brand-accent-text focus:bg-brand-accent/15 focus:text-brand-accent-text'
        : 'hover:bg-brand-main hover:text-brand-text-primary focus:bg-brand-main focus:text-brand-text-primary'}"
  {role}
  aria-checked={checked}
>
  {#if leading}
    {@render leading()}
  {:else if Icon}
    <Icon
      class="w-3.5 h-3.5 shrink-0 {disabled
        ? 'text-brand-text-secondary'
        : destructive
          ? 'text-brand-text-primary'
          : accent
            ? 'text-brand-accent-text'
            : 'text-brand-text-secondary'}"
    />
  {/if}
  <span
    class={{
      "font-semibold": isDefault || (radio && checked),
      truncate,
      "flex-1": truncate,
    }}
  >
    {label}
  </span>
  {#if isDefault}
    <kbd class="ms-auto ps-4 font-sans text-[11px] text-brand-text-secondary" aria-hidden="true">
      ↵
    </kbd>
  {:else if shortcut}
    <kbd class="ms-auto ps-4 font-sans text-[11px] text-brand-text-secondary">{shortcut}</kbd>
  {/if}
  {#if trailing}
    <span class="flex items-center gap-1.5 shrink-0 {truncate ? '' : 'ms-auto'}">
      {@render trailing()}
    </span>
  {/if}
  {#if checked !== undefined}
    <CheckIcon
      class="w-3.5 h-3.5 shrink-0 text-brand-accent-text {truncate || trailing
        ? ''
        : 'ms-auto'} {checked ? '' : 'invisible'}"
      aria-hidden="true"
    />
  {/if}
</button>
