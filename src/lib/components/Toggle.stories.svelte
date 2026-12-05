<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import Toggle from "./Toggle.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Toggle",
    component: Toggle,
    args: { checked: true, onchange: fn(), label: "Crossfade between tracks", disabled: false },
  });
</script>

<Story name="On" />
<Story name="Off" args={{ checked: false }} />
<Story name="Custom state text" args={{ onText: "Online", offText: "Offline" }} />
<Story name="Without state text" args={{ showOnOffLabel: false }} />
<Story name="Disabled" args={{ disabled: true }} />
