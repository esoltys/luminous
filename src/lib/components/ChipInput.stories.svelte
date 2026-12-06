<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import { userEvent } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import ChipInput from "./ChipInput.svelte";
  import FormField from "./FormField.svelte";

  const { Story } = defineMeta({
    title: "Primitives/ChipInput",
    component: ChipInput,
    args: {
      id: "genre",
      value: "Folk Metal; Progressive Metal",
      placeholder: "Add a genre",
      disabled: false,
    },
  });
</script>

<!-- Labelled the way the tag editors label it, through FormField. -->
{#snippet template(args: ComponentProps<typeof ChipInput>)}
  <div class="w-80">
    <FormField label="Genre" for="genre">
      <ChipInput {...args} />
    </FormField>
  </div>
{/snippet}

<Story name="With chips" {template} />
<Story name="Empty" args={{ value: "" }} {template} />
<!-- Suggestions only appear while typing, so the story types the start of a
     genre to open the list (values already added as chips are left out). -->
<Story
  name="With suggestions"
  {template}
  args={{
    value: "Folk Metal",
    suggestions: ["Folk Metal", "Folk Rock", "Folktronica", "Progressive Metal", "Symphonic Metal"],
  }}
  play={async ({ canvasElement }) => {
    const input = canvasElement.querySelector("input");
    if (input) await userEvent.type(input, "Fo");
  }}
/>
<Story
  name="Disabled"
  parameters={{
    ...a11yWaivers({
      "color-contrast": { reason: "inactive control; WCAG 1.4.3 exempts it" },
    }),
  }}
  args={{ disabled: true }}
  {template}
/>
