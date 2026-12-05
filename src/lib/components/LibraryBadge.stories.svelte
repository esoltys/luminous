<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import LibraryBadge from "./LibraryBadge.svelte";

  // A music folder's badge: the icon and colour the user picked for it (or the
  // defaults), with its nickname or path. An unavailable folder (a drive that
  // isn't connected) shows a warning.
  const { Story } = defineMeta({
    title: "Primitives/LibraryBadge",
    component: LibraryBadge,
    args: {
      directory: {
        path: "D:/Music",
        nickname: "Music",
        icon: null,
        color: null,
        is_available: true,
      },
      size: "sm",
      showName: true,
    },
    argTypes: { size: { control: "inline-radio", options: ["xs", "sm", "md"] } },
  });
</script>

<Story name="Default" />
<Story
  name="Custom icon and colour"
  args={{
    directory: {
      path: "\\\\nas\\music",
      nickname: "NAS",
      icon: "hard-drive",
      color: "#38bdf8",
      is_available: true,
    },
  }}
/>
<Story
  name="Unavailable"
  args={{
    directory: { path: "E:/Music", nickname: "USB drive", icon: "usb", is_available: false },
  }}
/>
<Story name="Icon only" args={{ showName: false }} />
<Story name="Medium" args={{ size: "md" }} />
