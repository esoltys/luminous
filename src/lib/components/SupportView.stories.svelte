<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import SupportView from "./SupportView.svelte";

  const { Story } = defineMeta({
    title: "Views/SupportView",
    component: SupportView,
    render: template,
  });
</script>

{#snippet template()}
  <div class="h-[40rem] w-full">
    <SupportView />
  </div>
{/snippet}

<Story name="Default" />
