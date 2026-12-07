<!--
  @component
  Single-choice radio group supporting native radio lists (`variant="list"`), segmented pill groups
  (`variant="segmented"`), and custom card options via the `option` snippet.
  Owns `role="radiogroup"`, unique `name` generation, `aria-checked`, disabled state, and
  RTL-aware roving-focus arrow-key navigation.
-->
<script lang="ts" module>
  export interface RadioOption<V extends string | number | boolean> {
    value: V;
    label: string;
    description?: string;
    trailing?: string;
    disabled?: boolean;
  }
</script>

<script lang="ts" generics="T extends string | number | boolean">
  import type { Snippet } from "svelte";

  interface Props {
    options: readonly RadioOption<T>[];
    value?: T;
    onchange?: (value: T) => void;
    variant?: "list" | "segmented";
    name?: string;
    ariaLabel?: string;
    ariaLabelledby?: string;
    disabled?: boolean;
    class?: string;
    /** Custom inner markup for each option button (e.g., rich cards). */
    option?: Snippet<[RadioOption<T>, { selected: boolean; disabled: boolean }]>;
    /** Class applied to each `<button role="radio">` when using `option` snippet or `segmented`. */
    optionClass?:
      string | ((opt: RadioOption<T>, state: { selected: boolean; disabled: boolean }) => string);
  }

  let {
    options,
    value = $bindable(),
    onchange,
    variant = "list",
    name,
    ariaLabel,
    ariaLabelledby,
    disabled = false,
    class: className = "",
    option,
    optionClass,
  }: Props = $props();

  const generatedName = $props.id();
  let groupName = $derived(name ?? `radio-group-${generatedName}`);
  let buttonEls = $state<(HTMLButtonElement | undefined)[]>([]);

  let focusableIndex = $derived.by(() => {
    const selectedIdx = options.findIndex((o) => o.value === value && !disabled && !o.disabled);
    if (selectedIdx >= 0) return selectedIdx;
    return options.findIndex((o) => !disabled && !o.disabled);
  });

  function select(nextValue: T) {
    value = nextValue;
    onchange?.(nextValue);
  }

  function resolveOptionClass(
    opt: RadioOption<T>,
    state: { selected: boolean; disabled: boolean },
  ): string {
    if (!optionClass) return "";
    return typeof optionClass === "function" ? optionClass(opt, state) : optionClass;
  }

  function handleRadioKeydown(
    e: KeyboardEvent & { currentTarget: HTMLButtonElement },
    index: number,
  ) {
    const isRtl =
      typeof getComputedStyle === "function" &&
      getComputedStyle(e.currentTarget).direction === "rtl";
    const nextKey = isRtl ? "ArrowLeft" : "ArrowRight";
    const prevKey = isRtl ? "ArrowRight" : "ArrowLeft";

    let step = 0;
    let targetIndex = -1;

    if (e.key === "ArrowDown" || e.key === nextKey) {
      step = 1;
    } else if (e.key === "ArrowUp" || e.key === prevKey) {
      step = -1;
    } else if (e.key === "Home") {
      targetIndex = options.findIndex((o) => !disabled && !o.disabled);
    } else if (e.key === "End") {
      for (let i = options.length - 1; i >= 0; i--) {
        if (!disabled && !options[i].disabled) {
          targetIndex = i;
          break;
        }
      }
    } else {
      return;
    }

    e.preventDefault();

    if (step !== 0 && options.length > 0) {
      for (let offset = 1; offset <= options.length; offset++) {
        const candidate = (index + step * offset + options.length) % options.length;
        if (!disabled && !options[candidate].disabled) {
          targetIndex = candidate;
          break;
        }
      }
    }

    if (targetIndex >= 0) {
      select(options[targetIndex].value);
      buttonEls[targetIndex]?.focus();
    }
  }
</script>

{#if option}
  <div role="radiogroup" aria-label={ariaLabel} aria-labelledby={ariaLabelledby} class={className}>
    {#each options as opt, i (String(opt.value))}
      {@const isSelected = value === opt.value}
      {@const isDisabled = disabled || Boolean(opt.disabled)}
      <button
        bind:this={buttonEls[i]}
        type="button"
        role="radio"
        aria-checked={isSelected}
        disabled={isDisabled}
        tabindex={i === focusableIndex ? 0 : -1}
        onclick={() => select(opt.value)}
        onkeydown={(e) => handleRadioKeydown(e, i)}
        class="focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent/50 {resolveOptionClass(
          opt,
          { selected: isSelected, disabled: isDisabled },
        )}"
      >
        {@render option(opt, { selected: isSelected, disabled: isDisabled })}
      </button>
    {/each}
  </div>
{:else if variant === "segmented"}
  <div
    role="radiogroup"
    aria-label={ariaLabel}
    aria-labelledby={ariaLabelledby}
    class="inline-flex rounded-lg bg-brand-main/60 border border-brand-border/40 p-0.5 {className}"
  >
    {#each options as opt, i (String(opt.value))}
      {@const isSelected = value === opt.value}
      {@const isDisabled = disabled || Boolean(opt.disabled)}
      <button
        bind:this={buttonEls[i]}
        type="button"
        role="radio"
        aria-checked={isSelected}
        disabled={isDisabled}
        tabindex={i === focusableIndex ? 0 : -1}
        onclick={() => select(opt.value)}
        onkeydown={(e) => handleRadioKeydown(e, i)}
        class="px-3 py-1 rounded-md text-xs font-semibold transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent/50 disabled:opacity-50 disabled:cursor-not-allowed {isSelected
          ? 'bg-brand-accent/20 text-brand-text-primary'
          : 'text-brand-text-secondary hover:text-brand-text-primary'} {resolveOptionClass(opt, {
          selected: isSelected,
          disabled: isDisabled,
        })}"
      >
        {opt.label}
      </button>
    {/each}
  </div>
{:else}
  <div
    role="radiogroup"
    aria-label={ariaLabel}
    aria-labelledby={ariaLabelledby}
    class="flex flex-col gap-2 {className}"
  >
    {#each options as opt (String(opt.value))}
      {@const isSelected = value === opt.value}
      {@const isDisabled = disabled || Boolean(opt.disabled)}
      <label
        class="flex {opt.description ? 'items-start' : 'items-center'} gap-2 select-none {isDisabled
          ? 'opacity-50 cursor-not-allowed'
          : 'cursor-pointer'}"
      >
        <input
          type="radio"
          name={groupName}
          checked={isSelected}
          disabled={isDisabled}
          onchange={() => select(opt.value)}
          class="w-4 h-4 accent-brand-accent shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent/50 focus-visible:ring-offset-1 focus-visible:ring-offset-brand-main disabled:cursor-not-allowed {opt.description
            ? 'mt-0.5'
            : ''}"
        />
        <span class="flex-1 min-w-0 flex flex-col">
          <span class="text-sm text-brand-text-primary truncate">{opt.label}</span>
          {#if opt.description}
            <span class="text-xs text-brand-text-secondary leading-relaxed">{opt.description}</span>
          {/if}
        </span>
        {#if opt.trailing}
          <span class="text-xs text-brand-text-secondary tabular-nums shrink-0">
            {opt.trailing}
          </span>
        {/if}
      </label>
    {/each}
  </div>
{/if}
