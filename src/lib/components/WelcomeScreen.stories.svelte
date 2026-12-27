<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import WelcomeScreen from "./WelcomeScreen.svelte";

  const { Story } = defineMeta({
    title: "Dialogs/WelcomeScreen",
    component: WelcomeScreen,
    args: { onDone: fn() },
    parameters: { layout: "fullscreen" },
  });
</script>

<Story name="Quick start" parameters={{ ipc: { quick_start_folder: "C:\\Users\\Sam\\Music" } }} />

<Story name="No music folder" />
