<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Input from "./Input.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Input",
    component: Input,
    args: { placeholder: "Album title", value: "", size: "md", disabled: false },
    argTypes: {
      size: { control: "inline-radio", options: ["md", "sm"] },
      surface: { control: "inline-radio", options: ["main", "sidebar"] },
    },
  });
</script>

<Story name="Empty" />
<Story name="With value" args={{ value: "In Rainbows" }} />
<Story name="Small" args={{ size: "sm", value: "2007" }} />
<Story name="Highlighted" args={{ value: "Radiohead", highlighted: true }} />
<Story name="Pill search" args={{ pill: true, placeholder: "Search your library" }} />
<Story name="Disabled" args={{ value: "Read-only", disabled: true }} />
