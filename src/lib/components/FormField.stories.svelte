<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import FormField from "./FormField.svelte";
  import Input from "./Input.svelte";

  // A labelled field in the editors' two-column form grid (album and artist
  // tag editors). `tooltip` adds a help icon whose text is also read as the
  // field's description.
  const { Story } = defineMeta({
    title: "Primitives/FormField",
    component: FormField,
    render: template,
    args: { label: "Album", for: "story-field", span2: false },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof FormField>, "children">)}
  <div class="grid w-[28rem] grid-cols-2 gap-4">
    <FormField {...args}>
      <Input id={args.for} value="Music Has the Right to Children" />
    </FormField>
  </div>
{/snippet}

<Story name="Default" />
<Story
  name="With help"
  args={{
    label: "Sort artist",
    tooltip: "How the artist sorts in lists, e.g. 'Beatles, The'.",
  }}
/>
<Story name="Full width" args={{ span2: true }} />
