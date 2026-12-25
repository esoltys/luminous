<!--
  @component
  Picks one of a visualizer's variants: a button naming the current one, opening a
  filterable list, with pinned variants first. A label's `/` separates folders: the name
  after the last one is shown whole (up to two lines), the folders under it, and the filter
  matches both. Only the rows in view are rendered, since a preset folder can hold thousands
  of files. The list is a grid rather than a listbox so each row can hold its pin button.
-->
<script lang="ts">
  import { tick } from "svelte";
  import {
    CaretDownIcon as CaretDown,
    PaletteIcon as Palette,
    PushPinIcon as Pin,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import type { VisualizerVariants } from "../visualizers/types";
  import Button from "./Button.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import Input from "./Input.svelte";
  import Popover from "./Popover.svelte";

  let { variants }: { variants: VisualizerVariants } = $props();

  // Fixed, since only the rows in view are rendered: two lines of name and one of folders.
  const ROW_PX = 52;
  const VIEW_ROWS = 7;
  const WIDTH_PX = 460;
  const OVERSCAN = 4;

  let anchor = $state<HTMLElement | null>(null);
  let open = $state(false);
  let names = $state.raw<readonly string[]>([]);
  let query = $state("");
  let active = $state(0);
  let scrollTop = $state(0);
  let list = $state<HTMLElement | null>(null);

  let selected = $derived(variants.selected());
  let pinned = $derived(variants.pinned());
  // Pinned first; each group keeps the preset's own order.
  let matches = $derived.by(() => {
    const wanted = query.trim().toLocaleLowerCase();
    const found = wanted
      ? names.filter((n) => variants.label(n).toLocaleLowerCase().includes(wanted))
      : names;
    return [...found.filter((n) => pinned.has(n)), ...found.filter((n) => !pinned.has(n))];
  });
  let first = $derived(Math.max(0, Math.floor(scrollTop / ROW_PX) - OVERSCAN));
  let shown = $derived(matches.slice(first, first + VIEW_ROWS + 2 * OVERSCAN));

  /** A label as the name to read and the folders it is in. */
  function parts(name: string) {
    const label = variants.label(name);
    const slash = label.lastIndexOf("/");
    return { label, name: label.slice(slash + 1), folder: label.slice(0, Math.max(0, slash)) };
  }

  async function toggle() {
    if (open) {
      open = false;
      return;
    }
    // Listed on each opening, so files added meanwhile are there.
    names = await variants.list().catch((e) => {
      console.error("Failed to list visualizer variants:", e);
      return [];
    });
    query = "";
    // With pins the list opens on them, even if the selected preset is further down.
    const pinsAbove = pinned.has(matches[0] ?? "") && !pinned.has(selected ?? "");
    active = pinsAbove ? 0 : Math.max(0, matches.indexOf(selected ?? ""));
    scrollTop = 0;
    open = true;
    await tick();
    list?.closest<HTMLElement>("[role='dialog']")?.querySelector("input")?.focus();
    reveal();
  }

  /** Scrolls the highlighted row into view. */
  function reveal() {
    if (!list) return;
    const top = active * ROW_PX;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (top + ROW_PX > list.scrollTop + VIEW_ROWS * ROW_PX) {
      list.scrollTop = top - (VIEW_ROWS - 1) * ROW_PX;
    }
    scrollTop = list.scrollTop;
  }

  function choose(name: string | undefined) {
    if (name === undefined) return;
    variants.select(name);
    open = false;
  }

  // The highlight and scroll stay put, so several can be pinned in a row.
  function togglePin(name: string | undefined) {
    if (name !== undefined) variants.setPinned(name, !pinned.has(name));
  }

  function onkeydown(e: KeyboardEvent) {
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (step && matches.length) {
      e.preventDefault();
      active = (active + step + matches.length) % matches.length;
      reveal();
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) {
        e.stopPropagation();
        togglePin(matches[active]);
      } else {
        choose(matches[active]);
      }
    }
    if (e.key === "Escape") {
      e.preventDefault();
      open = false;
    }
    // Plain keys typed here must not reach the app (Space plays, Escape leaves the stage);
    // its modified shortcuts still do.
    if (e.key !== "Tab" && !e.ctrlKey && !e.metaKey && !e.altKey) e.stopPropagation();
  }

  function onfilter() {
    active = 0;
    if (list) list.scrollTop = 0;
    scrollTop = 0;
  }
</script>

<div bind:this={anchor}>
  <Button
    variant="secondary"
    size="sm"
    onclick={toggle}
    aria-haspopup="dialog"
    aria-expanded={open}
  >
    <span class="truncate max-w-72" title={selected ? variants.label(selected) : undefined}>
      {selected ? parts(selected).name : i18n.t("visualizers.choosePreset")}
    </span>
    <CaretDown class="w-3 h-3 shrink-0" />
  </Button>
</div>

{#if open && anchor}
  <Popover
    {anchor}
    title={i18n.t("visualizers.choosePreset")}
    widthPx={Math.min(WIDTH_PX, window.innerWidth - 16)}
    onClose={() => (open = false)}
  >
    <div class="p-2 flex flex-col gap-2">
      <Input
        type="search"
        bind:value={query}
        oninput={onfilter}
        {onkeydown}
        role="combobox"
        aria-expanded="true"
        aria-controls="variant-picker-list"
        aria-haspopup="grid"
        aria-activedescendant={matches.length ? `variant-picker-${active}` : undefined}
        aria-label={i18n.t("visualizers.filterPresets")}
        placeholder={i18n.t("visualizers.filterPresets")}
      />
      <div
        bind:this={list}
        id="variant-picker-list"
        role="grid"
        aria-label={i18n.t("visualizers.choosePreset")}
        aria-rowcount={matches.length}
        class="overflow-y-auto custom-scrollbar"
        style="max-height: {VIEW_ROWS * ROW_PX}px"
        onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
      >
        <div class="relative" style="height: {matches.length * ROW_PX}px">
          {#each shown as name, i (name)}
            {const index = $derived(first + i)}
            {const row = $derived(parts(name))}
            {const failed = $derived(variants.failed?.(name) ?? false)}
            {const themed = $derived(variants.themed?.(name) ?? false)}
            {const isPinned = $derived(pinned.has(name))}
            <!-- A press keeps focus in the filter box: a focused pin button would take the keys,
                 and lose them when its row moves out of view. -->
            <div
              role="row"
              tabindex="-1"
              aria-rowindex={index + 1}
              onmousedown={(e) => e.preventDefault()}
              onpointermove={() => (active = index)}
              class="absolute inset-x-0 flex items-center gap-1 pr-1 rounded-md text-xs {index ===
              active
                ? 'bg-brand-accent/20'
                : ''} {name === selected ? 'text-brand-accent-text font-medium' : ''}"
              style="top: {index * ROW_PX}px; height: {ROW_PX}px"
            >
              <!-- svelte-ignore a11y_click_events_have_key_events — the filter box handles the keys -->
              <div
                id="variant-picker-{index}"
                role="gridcell"
                tabindex="-1"
                aria-selected={name === selected}
                onclick={() => choose(name)}
                class="flex flex-1 min-w-0 h-full items-center pl-2 cursor-pointer"
              >
                {#if failed}
                  <span
                    class="mr-1.5 shrink-0"
                    role="img"
                    title={i18n.t("visualizers.presetFailed")}
                    aria-label={i18n.t("visualizers.presetFailed")}
                  >
                    <AlertTriangle class="w-3.5 h-3.5 text-brand-text-primary" />
                  </span>
                {:else if themed}
                  <span
                    class="mr-1.5 shrink-0"
                    role="img"
                    title={i18n.t("visualizers.presetThemed")}
                    aria-label={i18n.t("visualizers.presetThemed")}
                  >
                    <Palette class="w-3.5 h-3.5 text-brand-accent-text" />
                  </span>
                {/if}
                <span class="min-w-0" title={row.label}>
                  <span class="line-clamp-2 break-words leading-4 {failed ? 'line-through' : ''}">
                    {row.name}
                  </span>
                  {#if row.folder}
                    <span class="block truncate text-[10px] leading-3.5 text-brand-text-secondary">
                      {row.folder}
                    </span>
                  {/if}
                </span>
              </div>
              <div role="gridcell" class="shrink-0">
                <IconActionButton
                  variant="ghost"
                  size="sm"
                  tabindex={-1}
                  title={i18n.t(isPinned ? "visualizers.unpinPreset" : "visualizers.pinPreset", {
                    name: row.name,
                  })}
                  onclick={() => togglePin(name)}
                  class={isPinned || index === active ? "" : "opacity-0"}
                >
                  {#snippet icon()}
                    <Pin class="w-3.5 h-3.5" weight={isPinned ? "fill" : "regular"} />
                  {/snippet}
                </IconActionButton>
              </div>
            </div>
          {/each}
        </div>
      </div>
      {#if matches.length}
        <p class="px-2 text-[10px] text-brand-text-secondary">
          {i18n.t("visualizers.pinShortcut")}
        </p>
      {:else}
        <p class="px-2 pb-1 text-xs text-brand-text-secondary">
          {i18n.t("visualizers.noMatchingPresets")}
        </p>
      {/if}
    </div>
  </Popover>
{/if}
