<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn, userEvent } from "storybook/test";
  import {
    PlayIcon,
    QueueIcon,
    PlaylistIcon,
    PencilSimpleIcon,
    InfoIcon,
    TrashIcon,
    MusicNotesIcon,
    RadioIcon,
  } from "phosphor-svelte";
  import PlusIcon from "./PlusIcon.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuSubmenu from "./ContextMenuSubmenu.svelte";

  // The right-click menu every list, card and row in Luminous builds on:
  // ContextMenu places and dismisses it, and ContextMenuItem, ContextMenuDivider
  // and ContextMenuSubmenu are its rows. The menu opens at the pointer, so each
  // story opens it at a fixed point in the frame.
  const { Story } = defineMeta({
    title: "Primitives/ContextMenu",
    component: ContextMenu,
    args: { x: 24, y: 24, onClose: fn() },
    parameters: {
      layout: "fullscreen",
      docs: { story: { inline: false, height: "360px" } },
    },
  });
</script>

{#snippet itemKinds(args: Omit<ComponentProps<typeof ContextMenu>, "children">)}
  <ContextMenu {...args}>
    <ContextMenuItem icon={PlayIcon} label="Play" accent isDefault onclick={fn()} />
    <ContextMenuItem icon={QueueIcon} label="Play next" shortcut="Ctrl+Shift+N" onclick={fn()} />
    <ContextMenuItem icon={PencilSimpleIcon} label="Edit tags" shortcut="Ctrl+T" onclick={fn()} />
    <ContextMenuItem
      icon={InfoIcon}
      label="Show file location"
      disabled
      title="The file is on a remote server"
      onclick={fn()}
    />
    <ContextMenuDivider />
    <ContextMenuItem icon={TrashIcon} label="Remove from library" destructive onclick={fn()} />
  </ContextMenu>
{/snippet}

{#snippet withSubmenu(args: Omit<ComponentProps<typeof ContextMenu>, "children">)}
  <ContextMenu {...args}>
    <ContextMenuItem icon={PlayIcon} label="Play" accent isDefault onclick={fn()} />
    <ContextMenuSubmenu icon={PlaylistIcon} label="Add to playlist">
      {#snippet children(close)}
        <ContextMenuItem icon={PlusIcon} label="New playlist…" onclick={close} />
        <ContextMenuDivider />
        <ContextMenuItem icon={MusicNotesIcon} label="Late night drives" onclick={close} />
        <ContextMenuItem icon={MusicNotesIcon} label="Morning coffee" onclick={close} />
      {/snippet}
    </ContextMenuSubmenu>
    <ContextMenuDivider />
    <ContextMenuItem icon={TrashIcon} label="Remove from library" destructive onclick={fn()} />
  </ContextMenu>
{/snippet}

{#snippet trailingAndChecked(args: Omit<ComponentProps<typeof ContextMenu>, "children">)}
  <ContextMenu {...args}>
    <ContextMenuItem icon={RadioIcon} label="Late night drives" accent truncate onclick={fn()}>
      {#snippet trailing()}
        <span class="label-small text-brand-accent-text px-1 py-0.5 rounded bg-brand-accent/15">
          Active
        </span>
      {/snippet}
    </ContextMenuItem>
    <ContextMenuItem icon={MusicNotesIcon} label="Morning coffee" truncate onclick={fn()} />
    <ContextMenuDivider />
    <ContextMenuItem label="Show track numbers" checked onclick={fn()} />
    <ContextMenuItem label="Show bitrate" checked={false} onclick={fn()} />
    <ContextMenuDivider />
    <ContextMenuItem label="Compact" radio checked onclick={fn()} />
    <ContextMenuItem label="Comfortable" radio checked={false} onclick={fn()} />
  </ContextMenu>
{/snippet}

<!-- Play is the menu's primary action (accent) and what Enter does (default);
     other rows can show a shortcut, be disabled with a reason, or be
     destructive. -->
<Story name="Item kinds" template={itemKinds} />
<!-- A submenu opens on hover, so the story hovers it. -->
<Story
  name="With submenu"
  template={withSubmenu}
  play={async ({ canvasElement }) => {
    const trigger = [...canvasElement.ownerDocument.querySelectorAll("[role=menuitem]")].find(
      (el) => el.textContent?.includes("Add to playlist"),
    );
    if (trigger) await userEvent.hover(trigger);
  }}
/>
<!-- `trailing` puts a badge or count at the row's end; `checked` makes a row a
     checkbox (or, with `radio`, one choice among several) with a check mark. -->
<Story name="Trailing content and checked rows" template={trailingAndChecked} />
