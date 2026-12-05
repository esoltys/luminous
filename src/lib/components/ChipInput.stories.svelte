<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { userEvent } from "storybook/test";
  import ChipInput from "./ChipInput.svelte";

  const { Story } = defineMeta({
    title: "Primitives/ChipInput",
    component: ChipInput,
    args: { value: "Folk Metal; Progressive Metal", placeholder: "Add a genre", disabled: false },
  });
</script>

<Story name="With chips" />
<Story name="Empty" args={{ value: "" }} />
<!-- Suggestions only appear while typing, so the story types the start of a
     genre to open the list (values already added as chips are left out). -->
<Story
  name="With suggestions"
  args={{
    value: "Folk Metal",
    suggestions: ["Folk Metal", "Folk Rock", "Folktronica", "Progressive Metal", "Symphonic Metal"],
  }}
  play={async ({ canvasElement }) => {
    const input = canvasElement.querySelector("input");
    if (input) await userEvent.type(input, "Fo");
  }}
/>
<Story name="Disabled" args={{ disabled: true }} />
