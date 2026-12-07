<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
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

<!-- Below the anchor, the default. -->
<Story name="Bottom">
  <PopoverStoryFrame placement="bottom" anchorClass="top-6 left-1/2 -translate-x-1/2" />
</Story>
<!-- Asked to open above an anchor at the top edge, there is no room, so it flips below. -->
<Story name="Top, flips below near the top edge">
  <PopoverStoryFrame placement="top" anchorClass="top-2 left-1/2 -translate-x-1/2" />
</Story>
<Story name="Top, near the bottom edge">
  <PopoverStoryFrame placement="top" anchorClass="bottom-6 left-1/2 -translate-x-1/2" />
</Story>
<!-- Beside the anchor, hugging the edge with more room. -->
<Story name="End, near the left edge">
  <PopoverStoryFrame placement="end" anchorClass="top-6 left-2" />
</Story>
<Story name="End, flips to the left near the right edge">
  <PopoverStoryFrame placement="end" anchorClass="top-6 right-2" />
</Story>
<Story name="Start, near the bottom edge">
  <PopoverStoryFrame placement="start" anchorClass="bottom-4 right-6" />
</Story>
<!-- Centred over an anchor in the corner, the panel is clamped inside the window. -->
<Story name="Bottom, clamped in the corner">
  <PopoverStoryFrame placement="bottom" anchorClass="top-4 right-2" />
</Story>
<Story name="Bottom, clamped in the left corner" args={{ onClose: fn() }}>
  <PopoverStoryFrame placement="bottom" anchorClass="top-4 left-2" />
</Story>
