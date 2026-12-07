<!--
  @component
  Single-choice group of `ToggleChip` controls.
  Owns `role="radiogroup"`, `aria-checked`, roving `tabindex`, and RTL-aware arrow-key navigation.
  When `value` matches no option (e.g. a custom value entered elsewhere), all chips render unchecked
  and roving focus starts on the first enabled chip.
-->
<script lang="ts" module>
  export interface ToggleChipOption<V extends string | number> {
    value: V;
    label: string;
    disabled?: boolean;
    title?: string;
  }
</script>

<script lang="ts" generics="T extends string | number">
  import type { Snippet } from "svelte";
  import { handleRadioGroupKeydown } from "../utils/radioKeydown";
  import ToggleChip, { type ToggleChipSize } from "./ToggleChip.svelte";

  interface Props {
    options: readonly ToggleChipOption<T>[];
    value: T;
    onchange: (value: T) => void;
    ariaLabel?: string;
    ariaLabelledby?: string;
    size?: ToggleChipSize;
    disabled?: boolean;
    testIdPrefix?: string;
    class?: string;
    /** Optional custom content per chip; defaults to `opt.label`. */
    option?: Snippet<[ToggleChipOption<T>, { selected: boolean; disabled: boolean }]>;
  }

  let {
    options,
    value,
    onchange,
    ariaLabel,
    ariaLabelledby,
    size = "md",
    disabled = false,
    testIdPrefix,
    class: className = "flex flex-wrap items-center gap-1.5",
    option,
  }: Props = $props();

  let chipEls = $state<(ToggleChip | undefined)[]>([]);

  let focusableIndex = $derived.by(() => {
    const selectedIdx = options.findIndex((o) => o.value === value && !disabled && !o.disabled);
    if (selectedIdx >= 0) return selectedIdx;
    return options.findIndex((o) => !disabled && !o.disabled);
  });

  function handleKeydown(e: KeyboardEvent & { currentTarget: HTMLButtonElement }, index: number) {
    handleRadioGroupKeydown(e, index, options, disabled, onchange, (targetIndex) =>
      chipEls[targetIndex]?.focus(),
    );
  }
</script>

<div role="radiogroup" aria-label={ariaLabel} aria-labelledby={ariaLabelledby} class={className}>
  {#each options as opt, i (String(opt.value))}
    {@const isSelected = value === opt.value}
    {@const isDisabled = disabled || Boolean(opt.disabled)}
    <ToggleChip
      bind:this={chipEls[i]}
      role="radio"
      pressed={isSelected}
      {size}
      disabled={isDisabled}
      title={opt.title}
      tabindex={i === focusableIndex ? 0 : -1}
      data-testid={testIdPrefix ? `${testIdPrefix}-${String(opt.value)}` : undefined}
      onclick={() => onchange(opt.value)}
      onkeydown={(e) => handleKeydown(e, i)}
    >
      {#if option}
        {@render option(opt, { selected: isSelected, disabled: isDisabled })}
      {:else}
        {opt.label}
      {/if}
    </ToggleChip>
  {/each}
</div>
