<!--
  @component
  Single-choice group of pill toggle chips composed on `RadioGroup`.
  `RadioGroup` owns `role="radiogroup"`, `aria-checked`, roving `tabindex`, and RTL-aware arrow-key
  navigation (including leaving all chips unchecked with focus on the first enabled chip when
  `value` matches no option); `toggleChipClasses` supplies the chip styling.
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
  import RadioGroup from "./RadioGroup.svelte";
  import { toggleChipClasses, type ToggleChipSize } from "./ToggleChip.svelte";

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
    option: callerOption,
  }: Props = $props();
</script>

<RadioGroup
  {options}
  {value}
  {onchange}
  {ariaLabel}
  {ariaLabelledby}
  {disabled}
  {testIdPrefix}
  class={className}
  optionClass={(_opt, { selected }) => toggleChipClasses({ size, pressed: selected })}
>
  {#snippet option(opt, state)}
    {#if callerOption}
      {@render callerOption(opt, state)}
    {:else}
      {opt.label}
    {/if}
  {/snippet}
</RadioGroup>
