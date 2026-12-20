<!--
  @component
  Cards / compact cards / rows view-mode toggle shared by every collection view that offers all
  three layouts. Thin domain wrapper around `SegmentedToggle` for `CollectionViewMode` and
  localized labels. -->
<script lang="ts">
  import { SquaresFourIcon, GridNineIcon, RowsIcon } from "phosphor-svelte";
  import type { CollectionViewMode } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";

  interface Props {
    mode: CollectionViewMode;
    onchange: (mode: CollectionViewMode) => void;
    /** Marks the pill as a guided-tour anchor (`data-walkthrough-target`). */
    walkthroughTarget?: string;
  }

  let { mode, onchange, walkthroughTarget }: Props = $props();

  let options = $derived([
    { value: "cards" as const, icon: SquaresFourIcon, ariaLabel: i18n.t("collection.viewCards") },
    { value: "compact" as const, icon: GridNineIcon, ariaLabel: i18n.t("collection.viewCompact") },
    { value: "rows" as const, icon: RowsIcon, ariaLabel: i18n.t("collection.viewRows") },
  ]);
</script>

<SegmentedToggle
  {options}
  value={mode}
  {onchange}
  ariaLabel={`${i18n.t("collection.viewCards")} / ${i18n.t("collection.viewCompact")} / ${i18n.t("collection.viewRows")}`}
  surface="sidebar"
  {walkthroughTarget}
/>
