<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import SupportExtrasSection from "./SupportExtrasSection.svelte";

  const { Story } = defineMeta({
    title: "Cards/SupportExtrasSection",
    component: SupportExtrasSection,
    render: template,
  });
</script>

{#snippet template()}
  <div class="@container w-full max-w-3xl">
    <SupportExtrasSection />
  </div>
{/snippet}

<Story name="Default" />
<Story name="Narrow">
  {#snippet template()}
    <div class="@container w-[20rem]">
      <SupportExtrasSection />
    </div>
  {/snippet}
</Story>
