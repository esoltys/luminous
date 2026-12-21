<!--
  @component
  A text field for multi-value tags such as genres. Each value shows as a removable chip, and typing offers matching `suggestions` that aren't already chips. Reads and writes the values as one `;`-separated string, the way tags store them.
-->
<script lang="ts">
  import { tick } from "svelte";
  import X from "./XIcon.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { parseMultiValue, joinMultiValue } from "../utils/multiValue";

  interface Props {
    /** `; `-delimited value list, matching the shared multi-value storage
        format used by `songs.genre`/`artist`/`album_artist`/`composer`. */
    value?: string;
    id?: string;
    disabled?: boolean;
    placeholder?: string;
    class?: string;
    /** Fires on every draft keystroke, before a chip is committed. */
    oninput?: () => void;
    /** Existing values to autocomplete the draft against (e.g. every known
        genre, artist, or composer name) — shown as a dropdown of
        case-insensitive substring matches, excluding values already added
        as chips. Omit for plain free-text input with no suggestions. */
    suggestions?: string[];
  }

  let {
    value = $bindable(""),
    id,
    disabled = false,
    placeholder,
    class: className = "",
    oninput,
    suggestions,
  }: Props = $props();

  const uid = $props.id();
  const listboxId = `${uid}-suggestions`;

  let chips = $derived(parseMultiValue(value));
  let draft = $state("");
  let draggedIndex = $state<number | null>(null);
  let dragOverIndex = $state<number | null>(null);
  let showSuggestions = $state(false);
  let activeIndex = $state(-1);
  let hasSuggestions = $derived(suggestions !== undefined);

  let matchingSuggestions = $derived.by(() => {
    if (!suggestions || draft.trim() === "") return [];
    const query = draft.trim().toLowerCase();
    return suggestions
      .filter(
        (s) =>
          s.toLowerCase().includes(query) &&
          !chips.some((c) => c.toLowerCase() === s.toLowerCase()),
      )
      .slice(0, 8);
  });

  let suggestionsOpen = $derived(
    hasSuggestions && showSuggestions && matchingSuggestions.length > 0,
  );
  // Clamp against the current match list so `activeIndex` can never point out
  // of bounds even if `chips` or `suggestions` changes externally.
  let effectiveActiveIndex = $derived(
    activeIndex >= 0 && activeIndex < matchingSuggestions.length ? activeIndex : -1,
  );
  let activeOptionId = $derived(
    suggestionsOpen && effectiveActiveIndex >= 0
      ? `${listboxId}-opt-${effectiveActiveIndex}`
      : undefined,
  );

  function scrollActiveOptionIntoView(index: number) {
    tick().then(() => {
      const el = document.getElementById(`${listboxId}-opt-${index}`);
      if (el && typeof el.scrollIntoView === "function") {
        el.scrollIntoView({ block: "nearest" });
      }
    });
  }

  function pickSuggestion(name: string) {
    draft = name;
    commitDraft();
    showSuggestions = false;
    activeIndex = -1;
  }

  function reorderChip(fromIndex: number, toIndex: number) {
    if (disabled || fromIndex === toIndex) return;
    const next = [...chips];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    value = joinMultiValue(next);
  }

  // Chip reordering deliberately does NOT use the native HTML5 drag-and-drop
  // API (dragstart/dragover/drop). Tauri's window has dragDropEnabled: true
  // (needed for OS file-drop-to-import elsewhere in the app), and per Tauri's
  // documented behavior that intercepts native OS drag-drop at the webview
  // level in a way that prevents HTML5 DnD events from ever firing in-page —
  // dragstart never dispatches, so no amount of dragover/drop handling here
  // would help. Plain pointer-event tracking sidesteps that entirely.
  function handleChipPointerDown(e: PointerEvent, index: number) {
    if (disabled) return;
    e.preventDefault();
    draggedIndex = index;
  }

  function handleChipKeydown(e: KeyboardEvent, index: number) {
    if (disabled) return;
    if (e.key === "ArrowLeft" && index > 0) {
      e.preventDefault();
      reorderChip(index, index - 1);
    } else if (e.key === "ArrowRight" && index < chips.length - 1) {
      e.preventDefault();
      reorderChip(index, index + 1);
    } else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      removeChip(index);
    }
  }

  function handlePointerMove(e: PointerEvent) {
    if (draggedIndex === null) return;
    const target = (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest(
      "[data-chip-index]",
    );
    const index = target ? Number(target.getAttribute("data-chip-index")) : null;
    dragOverIndex = index !== null && !Number.isNaN(index) ? index : null;
  }

  function handlePointerUp() {
    if (draggedIndex !== null && dragOverIndex !== null) {
      reorderChip(draggedIndex, dragOverIndex);
    }
    draggedIndex = null;
    dragOverIndex = null;
  }

  function commitDraft() {
    // A single keystroke can contain more than one value (comma-separated
    // paste, or typed "Rock, Blues" then Enter) — split and add them all.
    const additions = parseMultiValue(draft.replace(/,/g, ";"));
    if (additions.length === 0) {
      draft = "";
      return;
    }

    const next = [...chips];
    for (const addition of additions) {
      if (!next.some((c) => c.toLowerCase() === addition.toLowerCase())) {
        next.push(addition);
      }
    }
    value = joinMultiValue(next);
    draft = "";
  }

  function removeChip(index: number) {
    if (disabled) return;
    value = joinMultiValue(chips.filter((_, i) => i !== index));
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" && hasSuggestions && matchingSuggestions.length > 0) {
      e.preventDefault();
      if (!showSuggestions) {
        showSuggestions = true;
        activeIndex = 0;
      } else {
        activeIndex =
          effectiveActiveIndex < matchingSuggestions.length - 1 ? effectiveActiveIndex + 1 : 0;
      }
      scrollActiveOptionIntoView(activeIndex);
    } else if (e.key === "ArrowUp" && hasSuggestions && matchingSuggestions.length > 0) {
      e.preventDefault();
      if (!showSuggestions) {
        showSuggestions = true;
        activeIndex = matchingSuggestions.length - 1;
      } else {
        activeIndex =
          effectiveActiveIndex > 0 ? effectiveActiveIndex - 1 : matchingSuggestions.length - 1;
      }
      scrollActiveOptionIntoView(activeIndex);
    } else if (e.key === "Escape" && suggestionsOpen) {
      // Dismiss suggestions first without closing an enclosing Modal (which
      // listens for Escape on window in the bubble phase).
      e.preventDefault();
      e.stopPropagation();
      showSuggestions = false;
      activeIndex = -1;
    } else if (e.key === "Enter") {
      // Enter here commits a chip (or picks the highlighted suggestion); it
      // must not also bubble up to the enclosing modal's "Enter submits the
      // form" handler and save/close the editor out from under the user.
      e.preventDefault();
      e.stopPropagation();
      if (suggestionsOpen && effectiveActiveIndex >= 0) {
        pickSuggestion(matchingSuggestions[effectiveActiveIndex]);
      } else {
        commitDraft();
        showSuggestions = false;
        activeIndex = -1;
      }
    } else if (e.key === ",") {
      // Comma always commits the typed draft literally, never the highlighted
      // suggestion.
      e.preventDefault();
      e.stopPropagation();
      commitDraft();
      activeIndex = -1;
    } else if (e.key === "Backspace" && draft === "" && chips.length > 0) {
      removeChip(chips.length - 1);
    }
  }
</script>

<svelte:window onpointermove={handlePointerMove} onpointerup={handlePointerUp} />

<div class="relative">
  <div
    class="flex flex-wrap items-center gap-1.5 border rounded-lg bg-brand-main px-2 py-1.5 min-h-9 focus-within:border-brand-accent transition-colors border-brand-border {disabled
      ? 'opacity-50'
      : ''} {className}"
  >
    {#each chips as chip, i (chip)}
      <span
        data-chip-index={i}
        class="inline-flex items-center gap-0.5 ps-2 pe-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 text-xs font-medium select-none touch-none transition-[opacity,box-shadow] {draggedIndex ===
        i
          ? 'opacity-40'
          : ''} {dragOverIndex === i && draggedIndex !== null && draggedIndex !== i
          ? 'ring-2 ring-brand-accent'
          : ''}"
      >
        {#if !disabled}
          <button
            type="button"
            onpointerdown={(e) => handleChipPointerDown(e, i)}
            onkeydown={(e) => handleChipKeydown(e, i)}
            title={i18n.t("chipInput.dragToReorder", {}, "Drag to reorder")}
            class="min-h-6 inline-flex items-center cursor-grab active:cursor-grabbing focus:outline-none focus-visible:underline"
          >
            {chip}
          </button>
          <button
            type="button"
            onclick={() => removeChip(i)}
            class="w-6 h-6 inline-flex items-center justify-center rounded-full text-brand-text-secondary hover:text-brand-text-primary transition-colors"
            aria-label={i18n.t("chipInput.removeItem", { value: chip })}
          >
            <X class="w-3 h-3" />
          </button>
        {:else}
          <span class="py-1 pe-1.5">{chip}</span>
        {/if}
      </span>
    {/each}
    <input
      {id}
      bind:value={draft}
      {disabled}
      placeholder={chips.length === 0 ? (placeholder ?? "") : ""}
      role={hasSuggestions ? "combobox" : undefined}
      aria-autocomplete={hasSuggestions ? "list" : undefined}
      aria-expanded={hasSuggestions ? suggestionsOpen : undefined}
      aria-controls={suggestionsOpen ? listboxId : undefined}
      aria-activedescendant={activeOptionId}
      onkeydown={handleKeydown}
      onfocus={() => {
        showSuggestions = true;
      }}
      onblur={() => {
        commitDraft();
        showSuggestions = false;
        activeIndex = -1;
      }}
      oninput={() => {
        showSuggestions = true;
        activeIndex = -1;
        oninput?.();
      }}
      class="flex-1 min-w-[80px] bg-transparent outline-none text-xs text-brand-text-primary placeholder:text-brand-text-secondary py-0.5"
    />
  </div>
  {#if suggestionsOpen}
    <ul
      id={listboxId}
      role="listbox"
      class="absolute z-20 top-full mt-1 left-0 right-0 max-h-40 overflow-y-auto rounded-lg bg-brand-sidebar border border-brand-border shadow-2xl"
    >
      {#each matchingSuggestions as name, i (name)}
        <li
          id="{listboxId}-opt-{i}"
          role="option"
          tabindex="-1"
          aria-selected={i === effectiveActiveIndex}
          onmouseenter={() => {
            activeIndex = i;
          }}
          onmousedown={(e) => {
            e.preventDefault();
            pickSuggestion(name);
          }}
          class="w-full text-start px-3 py-1.5 text-xs text-brand-text-primary cursor-pointer transition-colors {i ===
          effectiveActiveIndex
            ? 'bg-brand-accent/15'
            : ''}"
        >
          {name}
        </li>
      {/each}
    </ul>
  {/if}
</div>
