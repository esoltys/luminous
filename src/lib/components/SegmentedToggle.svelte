<!--
  @component
  Single-choice segmented control with two or more options and a sliding pill indicator.
  Equal grid columns ensure unequal label widths (across translations) never drift the pill.
  Semantics: a `role="group"` of `aria-pressed` buttons. A tab strip that switches panels is
  `Tabs`, not this. Options may carry an icon; the pill hides when `value` matches no option. -->
<script lang="ts" generics="T extends string">
  import type { Component } from "svelte";

  interface Option<V extends string> {
    value: V;
    label: string;
    /** Optional leading icon (a Phosphor/Lucide-style component taking `class`). */
    icon?: Component<{ class?: string }>;
  }

  interface Props {
    options: readonly Option<T>[];
    value: T;
    onchange: (value: T) => void;
    ariaLabel: string;
    disabled?: boolean;
    /** `md` is the default; `sm` is for dense rows. */
    size?: "sm" | "md";
    class?: string;
  }

  let {
    options,
    value,
    onchange,
    ariaLabel,
    disabled = false,
    size = "md",
    class: className = "",
  }: Props = $props();

  let activeIndex = $derived(options.findIndex((o) => o.value === value));
  let buttonSize = $derived(size === "sm" ? "text-[11px] px-2.5 py-1" : "text-xs px-4 py-1.5");
</script>

<div
  class="relative grid items-center bg-brand-main border border-brand-border rounded-[2rem] p-0.5 {className}"
  style:grid-template-columns="repeat({options.length}, minmax(0, 1fr))"
  role="group"
  aria-label={ariaLabel}
>
  {#if activeIndex >= 0}
    <!-- Logical inset keeps the slide direction right in RTL without a variant. -->
    <span
      class="absolute top-0.5 bottom-0.5 rounded-full bg-brand-accent shadow-sm pointer-events-none transition-[inset-inline-start] duration-200 ease-out {disabled
        ? 'opacity-50'
        : ''}"
      style:width="calc((100% - 4px) / {options.length})"
      style:inset-inline-start="calc(2px + {activeIndex} * (100% - 4px) / {options.length})"
      aria-hidden="true"
    ></span>
  {/if}
  {#each options as option (option.value)}
    <button
      type="button"
      class="relative z-10 inline-flex items-center justify-center gap-1 whitespace-nowrap font-semibold rounded-full transition-colors duration-200 {buttonSize} {value ===
      option.value
        ? 'text-brand-accent-contrast'
        : 'text-brand-text-secondary hover:text-brand-text-primary'}"
      onclick={() => onchange(option.value)}
      aria-pressed={value === option.value}
      {disabled}
    >
      {#if option.icon}
        {@const Icon = option.icon}
        <Icon class="w-3.5 h-3.5 shrink-0" />
      {/if}
      {option.label}
    </button>
  {/each}
</div>
