<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import InlineMessage from "./InlineMessage.svelte";

  const { Story } = defineMeta({
    title: "Primitives/InlineMessage",
    component: InlineMessage,
    render: template,
    args: { size: "default" },
    argTypes: {
      size: { control: "inline-radio", options: ["default", "compact"] },
      role: {
        control: "inline-radio",
        options: [undefined, "alert"],
        description:
          'Set "alert" for a message that appears in response to an action, so screen readers announce it. It does not change the look.',
      },
    },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof InlineMessage>, "children">)}
  <InlineMessage {...args}>
    This folder can't be read. Check that the drive is connected.
  </InlineMessage>
{/snippet}

<Story name="Default" />
<Story name="Compact" args={{ size: "compact" }} />
