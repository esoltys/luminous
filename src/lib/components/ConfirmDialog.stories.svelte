<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ConfirmDialog from "./ConfirmDialog.svelte";

  // A yes/no question in a Modal. `danger` marks a destructive or risky choice
  // with a warning icon; a plain question (offering an import) leaves it off.
  const { Story } = defineMeta({
    title: "Primitives/ConfirmDialog",
    component: ConfirmDialog,
    parameters: { layout: "fullscreen", docs: { story: { inline: false, height: "360px" } } },
    args: {
      title: "Discard your changes?",
      message: "The tags you edited on this album haven't been saved.",
      confirmLabel: "Discard",
      cancelLabel: "Keep editing",
      danger: true,
      onConfirm: fn(),
      onCancel: fn(),
    },
  });
</script>

<Story name="Risky choice" />
<Story
  name="Plain question"
  args={{
    title: "Import this playlist?",
    message: "Late night drives.m3u8 lists 42 songs, 40 of them in your library.",
    confirmLabel: "Import",
    cancelLabel: "Not now",
    danger: false,
  }}
/>
<!-- Newlines in the message are kept, for short lists. -->
<Story
  name="Multi-line message"
  args={{
    title: "Remove 3 folders?",
    message:
      "These folders and their songs leave your library:\n• D:/Music/Rips\n• D:/Music/Downloads\n• E:/Archive\nThe files stay on disk.",
    confirmLabel: "Remove",
  }}
/>
