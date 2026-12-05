<!--
  @component
  Two-option segmented control with an equal-width sliding pill indicator.
  Equal grid columns ensure unequal label widths (across translations) never drift the 50%-wide pill. -->
<script lang="ts" generics="T extends string">
  interface Option<V extends string> {
    value: V;
    label: string;
  }

  interface Props {
    options: readonly [Option<T>, Option<T>];
    value: T;
    onchange: (value: T) => void;
    ariaLabel: string;
    disabled?: boolean;
    class?: string;
  }

  let {
    options,
    value,
    onchange,
    ariaLabel,
    disabled = false,
    class: className = "",
  }: Props = $props();

  let isSecond = $derived(value === options[1].value);
</script>

<div
  class="relative grid grid-cols-2 items-center bg-brand-main border border-brand-border rounded-[2rem] p-0.5 {className}"
  role="group"
  aria-label={ariaLabel}
>
  <span
    class="absolute top-0.5 bottom-0.5 start-0.5 w-[calc(50%-2px)] rounded-full bg-brand-accent shadow-sm pointer-events-none transition-transform duration-200 ease-out {isSecond
      ? 'translate-x-full rtl:-translate-x-full'
      : 'translate-x-0'} {disabled ? 'opacity-50' : ''}"
    aria-hidden="true"
  ></span>
  {#each options as option (option.value)}
    <button
      type="button"
      class="relative z-10 whitespace-nowrap text-xs font-semibold px-4 py-1.5 rounded-full transition-colors duration-200 {value ===
      option.value
        ? 'text-brand-accent-contrast'
        : 'text-brand-text-secondary hover:text-brand-text-primary'}"
      onclick={() => onchange(option.value)}
      aria-pressed={value === option.value}
      {disabled}
    >
      {option.label}
    </button>
  {/each}
</div>
