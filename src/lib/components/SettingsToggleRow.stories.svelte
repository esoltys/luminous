<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import SettingsToggleRow from "./SettingsToggleRow.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  const { Story } = defineMeta({
    title: "Settings/SettingsToggleRow",
    component: SettingsToggleRow,
    render: template,
    args: {
      label: "Show album name",
      hint: "Include the album title in your Discord status.",
      checked: true,
      onchange: fn(),
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof SettingsToggleRow>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <div class="w-[28rem]">
        <SettingsToggleRow
          {...props}
          onchange={(checked) => {
            set({ checked });
            props.onchange(checked);
          }}
        />
      </div>
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="On" />
<Story name="Off" args={{ checked: false }} />
