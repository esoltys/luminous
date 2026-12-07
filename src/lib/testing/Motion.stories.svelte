<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import MotionPanel from "./MotionPanel.svelte";

  // Duration budget, easing rules, reduced-motion-aware Svelte transitions,
  // and CSS celebration keyframes. Toggle the Motion toolbar to preview reduced motion.
  const { Story } = defineMeta({
    title: "Foundations/Motion",
    component: MotionPanel,
    parameters: { layout: "padded" },
  });
</script>

<Story name="Motion and reduced motion" />
