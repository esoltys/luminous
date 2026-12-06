<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import { fn } from "storybook/test";
  import Button from "./Button.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Button",
    component: Button,
    render: template,
    args: { onclick: fn(), variant: "secondary", size: "md", disabled: false },
    argTypes: {
      variant: {
        control: "select",
        options: ["primary", "secondary", "accent-soft", "info", "warning"],
      },
      size: { control: "inline-radio", options: ["md", "sm"] },
    },
  });
</script>

{#snippet template(args: Record<string, unknown>)}
  <Button {...args}>Add to queue</Button>
{/snippet}

<Story name="Primary" args={{ variant: "primary" }} />
<Story name="Secondary" />
<Story
  name="Accent soft"
  parameters={{ ...a11yWaivers({ "color-contrast": { issue: 2645 } }) }}
  args={{ variant: "accent-soft" }}
/>
<Story
  name="Info"
  parameters={{ ...a11yWaivers({ "color-contrast": { issue: 2645 } }) }}
  args={{ variant: "info" }}
/>
<Story name="Warning" args={{ variant: "warning" }} />
<Story name="Small" args={{ size: "sm" }} />
<Story name="Disabled" args={{ variant: "primary", disabled: true }} />
<Story name="Toggle unpressed" args={{ pressed: false }} />
<Story name="Toggle pressed" args={{ pressed: true }} />
