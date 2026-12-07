<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import Textarea from "./Textarea.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Textarea",
    component: Textarea,
    args: {
      placeholder: "Write liner notes or a bio...",
      value: "",
      size: "md",
      surface: "main",
      rows: 4,
      mono: false,
      resize: "none",
      disabled: false,
    },
    argTypes: {
      size: { control: "inline-radio", options: ["md", "sm"] },
      surface: { control: "inline-radio", options: ["main", "sidebar"] },
      resize: { control: "inline-radio", options: ["none", "y", "both"] },
    },
  });
</script>

<Story name="Empty" />
<Story name="With value" args={{ value: "Recorded at Ocean Way Studios, 2007." }} />
<Story
  name="Monospace"
  args={{
    mono: true,
    resize: "y",
    rows: 5,
    value: "Preamp: -6.2 dB\nFilter 1: ON PK Fc 105 Hz Gain -4.5 dB Q 1.41",
  }}
/>
<Story name="Small sidebar" args={{ size: "sm", surface: "sidebar", rows: 3 }} />
<Story name="Disabled" args={{ value: "Read-only notes", disabled: true }} />
