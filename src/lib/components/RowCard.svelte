<!--
  @component
  Shared base shell for compact list rows. Wraps CardShell with `rowClasses(appearance)`,
  an optional ranked-chart `progressPercent` accent bar, and standardized slots for
  `prefix`, 44px `leading` art/icon, `children` body, `trailing` metadata, and `suffix` actions.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import CardShell from "./CardShell.svelte";
  import type { LabelledCoverTarget } from "../types/coverTarget";
  import { rowClasses, useCardAppearance } from "../utils/cardAppearance";

  interface Props extends Omit<HTMLAttributes<HTMLDivElement>, "children" | "onclick" | "prefix"> {
    /** Accessible name of the primary action, passed to CardShell. */
    label: string;
    onclick?: (e: MouseEvent) => void;
    ondblclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
    disabled?: boolean;
    /** Makes the row accept a dropped image as its cover art (#2748). */
    coverTarget?: LabelledCoverTarget;
    /** Proportional listening weight percentage [0, 100] for ranked charts (#1475). */
    progressPercent?: number;
    /** Leading interactive/rank element (lifted above CardShell's primary button). */
    prefix?: Snippet;
    /** Leading 44px art or icon slot. */
    leading?: Snippet;
    /** Main `min-w-0 flex-1` row body. */
    children: Snippet;
    /** Right-aligned non-interactive metadata (counts, dates), below interactive z-layer. */
    trailing?: Snippet;
    /** Trailing interactive controls (lifted above CardShell's primary button). */
    suffix?: Snippet;
    /** Extra classes applied to the `min-w-0 flex-1` body wrapper. */
    bodyClass?: string;
    /** Extra classes applied to the leading slot wrapper. */
    leadingClass?: string;
  }

  let {
    label,
    onclick,
    ondblclick,
    oncontextmenu,
    disabled = false,
    coverTarget,
    progressPercent,
    prefix,
    leading,
    children,
    trailing,
    suffix,
    bodyClass = "",
    leadingClass = "",
    class: className = "",
    ...rest
  }: Props = $props();

  const appearance = useCardAppearance();
</script>

<CardShell
  {label}
  {onclick}
  {ondblclick}
  {oncontextmenu}
  {disabled}
  {coverTarget}
  class="{rowClasses(appearance)} w-full overflow-hidden {className}"
  {...rest}
>
  {#if typeof progressPercent === "number" && progressPercent > 0}
    <div
      class="accent-bar absolute inset-y-0 start-0 rounded-lg bg-brand-accent/15 pointer-events-none transition-[width] duration-300 ease-out motion-reduce:transition-none"
      style="width: {Math.min(100, Math.max(0, progressPercent))}%;"
      data-testid="stats-accent-bar"
    ></div>
  {/if}

  {#if prefix}
    <div class="relative z-10 shrink-0">
      {@render prefix()}
    </div>
  {/if}

  {#if leading}
    <div class="relative z-[1] shrink-0 overflow-hidden {leadingClass}">
      {@render leading()}
    </div>
  {/if}

  <div class="relative z-[1] min-w-0 flex-1 {bodyClass}">
    {@render children()}
  </div>

  {#if trailing}
    <div class="relative z-[1] shrink-0">
      {@render trailing()}
    </div>
  {/if}

  {#if suffix}
    <div class="relative z-10 shrink-0 ms-auto flex items-center">
      {@render suffix()}
    </div>
  {/if}
</CardShell>
