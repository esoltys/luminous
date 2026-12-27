<!--
  @component
  Single-choice segmented control with two or more options and a sliding pill indicator.
  Equal grid columns ensure unequal label widths (across translations) never drift the pill.
  Semantics: a `role="group"` of `aria-pressed` buttons. A tab strip that switches panels is
  `Tabs`, not this. Options may carry an icon and/or label; when every option omits `label`,
  the control renders compact square icon-only segments (`ariaLabel` provides the accessible
  name and default `title` tooltip). The pill hides when `value` matches no option. -->
<script lang="ts" generics="T extends string">
  import type { Component } from "svelte";

  type Option<V extends string> = {
    value: V;
    /** Optional hover tooltip; defaults to `ariaLabel` for icon-only segments. */
    title?: string;
    /** Optional leading icon (a Phosphor/Lucide-style component taking `class`). */
    icon?: Component<{ class?: string }>;
  } & (
    | {
        label: string;
        /** Optional accessible override; visible `label` is used when omitted. */
        ariaLabel?: string;
      }
    | {
        label?: undefined;
        /** Required accessible name when `label` is omitted (also used as default `title`). */
        ariaLabel: string;
      }
  );

  interface Props {
    options: readonly Option<T>[];
    /** Leave undefined to select none. */
    value: T | undefined;
    onchange: (value: T) => void;
    ariaLabel: string;
    disabled?: boolean;
    /** `md` is the default; `sm` is for dense rows. */
    size?: "sm" | "md";
    /** Background surface token; `"sidebar"` gives subtle contrast on `bg-brand-main` headers. */
    surface?: "main" | "sidebar";
    /** Marks the control as a guided-tour anchor (`data-walkthrough-target`). */
    walkthroughTarget?: string;
    class?: string;
  }

  let {
    options,
    value,
    onchange,
    ariaLabel,
    disabled = false,
    size = "md",
    surface = "main",
    walkthroughTarget,
    class: className = "",
  }: Props = $props();

  let activeIndex = $derived(options.findIndex((o) => o.value === value));
  let iconOnly = $derived(options.every((o) => !o.label));
  let buttonSize = $derived(
    iconOnly
      ? size === "sm"
        ? "w-6 h-6"
        : "w-7 h-7"
      : size === "sm"
        ? "text-[11px] px-2.5 py-1"
        : "text-xs px-4 py-1.5",
  );
  let iconSize = $derived(iconOnly && size === "md" ? "w-4 h-4" : "w-3.5 h-3.5");
  let surfaceClass = $derived(surface === "sidebar" ? "bg-brand-sidebar" : "bg-brand-main");
</script>

<div
  data-walkthrough-target={walkthroughTarget}
  class="relative {iconOnly
    ? 'inline-grid'
    : 'grid'} items-center {surfaceClass} border border-brand-border rounded-[2rem] p-0.5 {className}"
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
      aria-label={option.ariaLabel}
      title={option.title ?? (option.label ? undefined : option.ariaLabel)}
      aria-pressed={value === option.value}
      {disabled}
    >
      {#if option.icon}
        {const Icon = $derived(option.icon)}
        <Icon class="{iconSize} shrink-0" />
      {/if}
      {#if option.label}
        {option.label}
      {/if}
    </button>
  {/each}
</div>
