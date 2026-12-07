<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Popover from "./Popover.svelte";
  import PopoverStoryFrame from "./PopoverStoryFrame.svelte";

  // A non-modal panel anchored to the control that opened it. Each story pins
  // the anchor to a different part of the frame so the placement can be seen
  // flipping and clamping against the window edge.
  const { Story } = defineMeta({
    title: "Primitives/Popover",
    component: Popover,
    parameters: {
      layout: "fullscreen",
      docs: { story: { inline: false, height: "420px" } },
    },
  });
</script>

{#snippet s0()}
  <PopoverStoryFrame placement="bottom" anchorClass="top-6 left-1/2 -translate-x-1/2" />
{/snippet}

{#snippet s1()}
  <PopoverStoryFrame placement="top" anchorClass="top-2 left-1/2 -translate-x-1/2" />
{/snippet}

{#snippet s2()}
  <PopoverStoryFrame placement="top" anchorClass="bottom-6 left-1/2 -translate-x-1/2" />
{/snippet}

{#snippet s3()}
  <PopoverStoryFrame placement="end" anchorClass="top-6 left-2" />
{/snippet}

{#snippet s4()}
  <PopoverStoryFrame placement="end" anchorClass="top-6 right-2" />
{/snippet}

{#snippet s5()}
  <PopoverStoryFrame placement="start" anchorClass="bottom-4 right-6" />
{/snippet}

{#snippet s6()}
  <PopoverStoryFrame placement="bottom" anchorClass="top-4 right-2" />
{/snippet}

{#snippet s7()}
  <PopoverStoryFrame placement="bottom" anchorClass="top-4 left-2" />
{/snippet}

<!-- Below the anchor, the default. -->
<Story name="Bottom" template={s0} />
<!-- Asked to open above an anchor at the top edge, there is no room, so it flips below. -->
<Story name="Top, flips below near the top edge" template={s1} />
<Story name="Top, near the bottom edge" template={s2} />
<!-- Beside the anchor, hugging the edge with more room. -->
<Story name="End, near the left edge" template={s3} />
<Story name="End, flips to the left near the right edge" template={s4} />
<Story name="Start, near the bottom edge" template={s5} />
<!-- Centred over an anchor in the corner, the panel is clamped inside the window. -->
<Story name="Bottom, clamped in the corner" template={s6} />
<Story name="Bottom, clamped in the left corner" template={s7} />
