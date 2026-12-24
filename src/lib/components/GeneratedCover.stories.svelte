<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import GeneratedCover from "./GeneratedCover.svelte";

  // The art shown where an album, song or radio station has no cover (#3239).
  const { Story } = defineMeta({
    title: "Primitives/GeneratedCover",
    component: GeneratedCover,
    render: template,
    args: { seed: "orchid-fields|paper-lanterns", radio: false },
  });
</script>

{#snippet template(args: { seed: string; radio?: boolean })}
  <div class="w-40 h-40 overflow-hidden rounded-lg">
    <GeneratedCover {...args} />
  </div>
{/snippet}

<Story name="Album" />
<Story name="Another album" args={{ seed: "mica-drift|slow-orbit" }} />
<Story name="Radio station" args={{ seed: "uuid-station-1", radio: true }} />
