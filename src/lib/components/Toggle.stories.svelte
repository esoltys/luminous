<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import Toggle from "./Toggle.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  const { Story } = defineMeta({
    title: "Inputs/Toggle",
    component: Toggle,
    render: template,
    args: { checked: true, onchange: fn(), label: "Crossfade between tracks", disabled: false },
  });
</script>

{#snippet template(args: ComponentProps<typeof Toggle>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <Toggle
        {...props}
        onchange={(checked) => {
          set({ checked });
          props.onchange?.(checked);
        }}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="On" />
<Story name="Off" args={{ checked: false }} />
<Story name="Custom state text" args={{ onText: "Online", offText: "Offline" }} />
<Story name="Without state text" args={{ showOnOffLabel: false }} />
<Story name="Disabled" args={{ disabled: true }} />
<!-- Shows the state inside a control that is itself the switch. -->
<Story name="State only">
  {#snippet template()}
    <Toggle checked />
  {/snippet}
</Story>
