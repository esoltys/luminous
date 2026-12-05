<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import ChipInput from "./ChipInput.svelte";

  const { Story } = defineMeta({
    title: "Primitives/ChipInput",
    component: ChipInput,
    args: { value: "Folk Metal; Progressive Metal", placeholder: "Add a genre", disabled: false },
  });
</script>

<Story name="With chips" />
<Story name="Empty" args={{ value: "" }} />
<Story
  name="With suggestions"
  args={{
    value: "Folk Metal",
    suggestions: ["Folk Metal", "Folk Rock", "Folktronica", "Progressive Metal", "Symphonic Metal"],
  }}
/>
<Story name="Disabled" args={{ disabled: true }} />
