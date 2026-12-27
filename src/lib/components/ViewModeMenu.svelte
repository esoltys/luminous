<!--
  @component
  The view switch as one button: it shows the current layout's icon and opens a menu that names the
  three. Used where several sections each keep their own layout, so the page isn't a column of
  unlabelled toggles; a single collection view uses `ViewModeToggle`. -->
<script lang="ts">
  import { SquaresFourIcon, GridNineIcon, RowsIcon } from "phosphor-svelte";
  import type { CollectionViewMode } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { CONTEXT_MENU_WIDTH_PX } from "../constants";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import IconActionButton from "./IconActionButton.svelte";

  interface Props {
    mode: CollectionViewMode;
    onchange: (mode: CollectionViewMode) => void;
  }

  let { mode, onchange }: Props = $props();

  const options = $derived([
    { value: "cards" as const, icon: SquaresFourIcon, label: i18n.t("collection.viewCards") },
    { value: "compact" as const, icon: GridNineIcon, label: i18n.t("collection.viewCompact") },
    { value: "rows" as const, icon: RowsIcon, label: i18n.t("collection.viewRows") },
  ]);
  const current = $derived(options.find((option) => option.value === mode) ?? options[0]);

  let buttonEl = $state<HTMLButtonElement>();
  let menu = $state<{ x: number; y: number } | null>(null);

  function toggle() {
    if (menu || !buttonEl) {
      menu = null;
      return;
    }
    const rect = buttonEl.getBoundingClientRect();
    menu = { x: rect.right - CONTEXT_MENU_WIDTH_PX, y: rect.bottom + 4 };
  }

  function choose(value: CollectionViewMode) {
    menu = null;
    onchange(value);
  }
</script>

<IconActionButton
  bind:buttonEl
  variant="ghost"
  size="md"
  onclick={(e) => {
    e.stopPropagation();
    toggle();
  }}
  title={current.label}
  onmousedown={(e) => {
    // Or the menu would close on the press and reopen on the click.
    if (menu) e.stopPropagation();
  }}
  haspopup="menu"
  expanded={menu !== null}
>
  {#snippet icon()}<current.icon class="w-5 h-5" />{/snippet}
</IconActionButton>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} onClose={() => (menu = null)}>
    {#each options as option (option.value)}
      <ContextMenuItem
        icon={option.icon}
        label={option.label}
        checked={option.value === mode}
        radio
        onclick={() => choose(option.value)}
      />
    {/each}
  </ContextMenu>
{/if}
