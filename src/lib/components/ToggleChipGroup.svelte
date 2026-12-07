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
    chipClass?: string;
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
    chipClass = "",
    option,
  }: Props = $props();

  let chipEls = $state<(ToggleChip | undefined)[]>([]);

  let focusableIndex = $derived.by(() => {
    const selectedIdx = options.findIndex((o) => o.value === value && !disabled && !o.disabled);
    if (selectedIdx >= 0) return selectedIdx;
    return options.findIndex((o) => !disabled && !o.disabled);
  });

  function handleKeydown(e: KeyboardEvent & { currentTarget: HTMLButtonElement }, index: number) {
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
      onchange(options[targetIndex].value);
      chipEls[targetIndex]?.focus();
    }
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
      class={chipClass}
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
