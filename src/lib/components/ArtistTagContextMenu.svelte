<script lang="ts">
  import {
    PencilSimpleIcon as Pencil,
    ArrowBendDownRightIcon as MoveUnder,
    ArrowLineUpIcon as ArrowUpToLine,
    TrashIcon as Trash2,
  } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuSubmenu from "./ContextMenuSubmenu.svelte";

  interface Props {
    x: number;
    y: number;
    name: string;
    /** True for a top-level card, false for a sub-tag chip — controls
     * whether "Promote to top-level tag" is offered. */
    isRoot: boolean;
    onRename: () => void;
    onPromote?: () => void;
    onDelete: () => void;
    onClose: () => void;
    /** Top-level cards this tag could move under — the keyboard route for drag-to-nest. */
    moveTargets?: string[];
    onMoveUnder?: (group: string) => void;
  }

  let {
    x,
    y,
    name,
    isRoot,
    onRename,
    onPromote,
    onDelete,
    onClose,
    moveTargets = [],
    onMoveUnder,
  }: Props = $props();
</script>

<ContextMenu {x} {y} {onClose}>
  <div
    class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
  >
    {name}
  </div>

  <ContextMenuItem
    icon={Pencil}
    label={i18n.t("songTags.renameTag", {}, "Rename")}
    onclick={() => {
      onRename();
      onClose();
    }}
  />

  {#if onMoveUnder && moveTargets.length > 0}
    <ContextMenuSubmenu
      icon={MoveUnder}
      label={i18n.t("songTags.moveUnderMenu", {}, "Move under…")}
    >
      {#snippet children(close)}
        {#each moveTargets as target (target)}
          <ContextMenuItem
            icon={MoveUnder}
            label={target}
            onclick={() => {
              onMoveUnder?.(target);
              close();
              onClose();
            }}
          />
        {/each}
      {/snippet}
    </ContextMenuSubmenu>
  {/if}

  {#if !isRoot && onPromote}
    <ContextMenuItem
      icon={ArrowUpToLine}
      label={i18n.t("songTags.promoteArtistTag", {}, "Promote to top-level tag")}
      onclick={() => {
        onPromote?.();
        onClose();
      }}
    />
  {/if}

  <ContextMenuDivider />

  <ContextMenuItem
    icon={Trash2}
    destructive
    label={i18n.t("songTags.deleteMenuItem", {}, "Delete…")}
    onclick={() => {
      onDelete();
      onClose();
    }}
  />
</ContextMenu>
