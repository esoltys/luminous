<!--
  @component
  Story harness for Popover: a button pinned to one spot of the frame with a Popover open on it, so each story can show a placement against a window edge.
-->
<script lang="ts">
  import Popover from "./Popover.svelte";
  import type { PopoverPlacement } from "../utils/popoverPlacement";

  interface Props {
    placement: PopoverPlacement;
    /** Where the anchor sits in the frame. */
    anchorClass: string;
    onClose?: () => void;
  }

  let { placement, anchorClass, onClose }: Props = $props();

  let anchor = $state<HTMLElement | null>(null);
  let open = $state(true);
</script>

<div class="absolute {anchorClass}">
  <button
    bind:this={anchor}
    type="button"
    class="rounded-lg border border-brand-border bg-brand-main px-3 py-1.5 text-xs text-brand-text-primary"
    onclick={() => (open = !open)}
  >
    Anchor
  </button>
</div>
{#if open && anchor}
  <Popover
    {anchor}
    {placement}
    title="Example popover"
    onClose={() => {
      open = false;
      onClose?.();
    }}
  >
    <div class="p-4 space-y-2 text-xs">
      <h2 class="text-sm font-semibold">Example popover</h2>
      <p class="text-brand-text-secondary">
        Opens {placement} of its anchor and stays inside the window.
      </p>
    </div>
  </Popover>
{/if}
