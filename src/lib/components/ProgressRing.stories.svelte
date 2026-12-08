<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import ProgressRing from "./ProgressRing.svelte";

  const { Story } = defineMeta({
    title: "Primitives/ProgressRing",
    component: ProgressRing,
    args: { fraction: 0.4, class: "w-8 h-8" },
    argTypes: { fraction: { control: { type: "range", min: 0, max: 1, step: 0.05 } } },
  });
</script>

<Story name="Starting" args={{ fraction: 0.05 }} />
<Story name="Partway" />
<Story name="Nearly done" args={{ fraction: 0.95 }} />
<Story name="With backdrop" args={{ fraction: 0.65, backdropClass: "fill-brand-sidebar" }} />
