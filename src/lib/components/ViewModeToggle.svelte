<!--
  @component
  Cards / rows view-mode toggle shared by every collection view that offers both layouts.
  Thin domain wrapper around `SegmentedToggle` for `CollectionViewMode` and localized labels. -->
<script lang="ts">
  import { SquaresFourIcon, RowsIcon } from "phosphor-svelte";
  import type { CollectionViewMode } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";

  interface Props {
    mode: CollectionViewMode;
    onChange: (mode: CollectionViewMode) => void;
    /** Marks the pill as a guided-tour anchor (`data-walkthrough-target`). */
    walkthroughTarget?: string;
  }

  let { mode, onChange, walkthroughTarget }: Props = $props();

  let options = $derived([
    { value: "cards" as const, icon: SquaresFourIcon, ariaLabel: i18n.t("collection.viewCards") },
    { value: "rows" as const, icon: RowsIcon, ariaLabel: i18n.t("collection.viewRows") },
  ]);
</script>

<SegmentedToggle
  {options}
  value={mode}
  onchange={onChange}
  ariaLabel={`${i18n.t("collection.viewCards")} / ${i18n.t("collection.viewRows")}`}
  surface="sidebar"
  {walkthroughTarget}
/>
