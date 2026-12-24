<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import MiniplayerProgress from "./MiniplayerProgress.svelte";

  const MINUTE = 60_000_000_000;

  const { Story } = defineMeta({
    title: "Player/MiniplayerProgress",
    component: MiniplayerProgress,
    args: { positionNanosec: 1.5 * MINUTE, lengthNanosec: 4 * MINUTE },
  });
</script>

{#snippet frame(
  args: { positionNanosec: number; lengthNanosec: number | null | undefined },
  art: string,
  dir: "ltr" | "rtl" = "ltr",
)}
  <div
    {dir}
    class="relative h-40 w-40 overflow-hidden border border-brand-border/30"
    style="background: {art}"
  >
    <MiniplayerProgress {...args} />
  </div>
{/snippet}

<Story name="Dark artwork">
  {#snippet template(args)}{@render frame(args, "#111")}{/snippet}
</Story>

<Story name="Light artwork">
  {#snippet template(args)}{@render frame(args, "#f4f1e8")}{/snippet}
</Story>

<Story name="Right to left">
  {#snippet template(args)}{@render frame(args, "#556", "rtl")}{/snippet}
</Story>

<!-- Live radio and streams have no length: nothing is drawn. -->
<Story name="Live (hidden)" args={{ lengthNanosec: undefined }}>
  {#snippet template(args)}{@render frame(args, "#556")}{/snippet}
</Story>
