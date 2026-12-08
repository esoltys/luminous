<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { FolderIcon, WarningIcon } from "phosphor-svelte";
  import StatusPill from "./StatusPill.svelte";

  const { Story } = defineMeta({
    title: "Primitives/StatusPill",
    component: StatusPill,
    args: { label: "Music", size: "sm", muted: false },
    argTypes: { size: { control: "inline-radio", options: ["xs", "sm"] } },
  });
</script>

<Story name="Default">
  {#snippet template(args)}
    <StatusPill {...args}>
      {#snippet icon(iconClass)}<FolderIcon class={iconClass} />{/snippet}
    </StatusPill>
  {/snippet}
</Story>

<Story name="Custom border" args={{ label: "NAS", borderColor: "#38bdf8" }}>
  {#snippet template(args)}
    <StatusPill {...args}>
      {#snippet icon(iconClass)}<FolderIcon class={iconClass} />{/snippet}
    </StatusPill>
  {/snippet}
</Story>

<Story name="Muted" args={{ label: "Disconnected", muted: true }}>
  {#snippet template(args)}
    <StatusPill {...args}>
      {#snippet icon(iconClass)}<WarningIcon class={iconClass} />{/snippet}
    </StatusPill>
  {/snippet}
</Story>

<Story name="Icon only" args={{ label: undefined }}>
  {#snippet template(args)}
    <StatusPill {...args}>
      {#snippet icon(iconClass)}<FolderIcon class={iconClass} />{/snippet}
    </StatusPill>
  {/snippet}
</Story>
