<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import Sidebar from "./Sidebar.svelte";

  // The whole navigation sidebar, driven by the same stores as the app. Its
  // section sub-items are inline buttons in Sidebar.svelte rather than a shared
  // component, so they are shown here in place (the reuse audit, #2610, covers
  // extracting them). With the shared fixtures' empty library there are no
  // pinned items or custom playlists.
  const { Story } = defineMeta({
    title: "Navigation/Sidebar",
    component: Sidebar,
    render: template,
    parameters: {
      layout: "fullscreen",
      // The sidebar fills the window's height; give it a window-sized frame on
      // the Docs page.
      docs: { story: { inline: false, height: "640px" } },
    },
    args: { width: 260 },
  });
</script>

{#snippet template(args: { width?: number })}
  <div class="flex h-screen">
    <Sidebar {...args} />
  </div>
{/snippet}

<Story name="Expanded" parameters={{ ...a11yWaivers({ "color-contrast": { issue: 2645 } }) }} />
<Story name="Collapsed" args={{ width: 64 }} />
