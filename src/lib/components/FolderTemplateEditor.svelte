<!--
  @component
  Shared folder-template selector and live sample preview used by Organize Files and
  Device Sync's "Folders on the device" modal. Renders built-in preset cards (with
  word outlines via `PresetOutline`), a Custom card revealing `TemplateInput`, and a
  live sample tree expanded by the backend `expand_template_samples` command.
-->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { FolderIcon as Folder, MusicNoteIcon as Music } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { findMatchingPreset, type TemplatePreset } from "../utils/organizePresets";
  import PresetOutline from "./PresetOutline.svelte";
  import TemplateInput from "./TemplateInput.svelte";

  export type TemplatePresetId = TemplatePreset["id"] | "custom";

  let {
    presets,
    value,
    onchange,
    preset,
    onPresetChange,
    inputId = "template-input",
  }: {
    /** Built-in presets to offer alongside Custom. */
    presets: readonly TemplatePreset[];
    /** Current template string. */
    value: string;
    /** Called when the user selects a built-in preset or edits the Custom template. */
    onchange: (template: string) => void;
    /** Optional controlled preset id (used by Organize when persisting preset separately). */
    preset?: TemplatePresetId;
    /** Optional callback when the user switches preset cards. */
    onPresetChange?: (preset: TemplatePresetId) => void;
    /** DOM id for the `TemplateInput` field when Custom is active. */
    inputId?: string;
  } = $props();

  let manualCustom = $state(false);
  const activePresetId = $derived<TemplatePresetId>(
    preset ?? (manualCustom ? "custom" : (findMatchingPreset(presets, value)?.id ?? "custom")),
  );

  function selectPreset(id: TemplatePresetId) {
    if (onPresetChange) {
      onPresetChange(id);
      return;
    }
    if (id === "custom") {
      manualCustom = true;
      return;
    }
    manualCustom = false;
    const target = presets.find((p) => p.id === id);
    if (target) onchange(target.template);
  }

  function presetCardClass(selected: boolean): string {
    return `flex flex-col justify-start text-start bg-brand-main/50 border-2 rounded-xl p-3 transition-colors duration-200 hover:border-brand-accent/40 ${
      selected ? "border-brand-accent shadow-md shadow-brand-accent/5" : "border-brand-border/60"
    }`;
  }

  // Compact sample data for the live tree preview (artist -> album -> tracks).
  interface PreviewSample {
    album_artist: string;
    artist: string;
    album: string;
    year: number;
    genre: string;
    disc?: number;
    disc_subtitle?: string;
    track?: number;
    title: string;
  }

  const PREVIEW_SAMPLES: PreviewSample[] = [
    {
      album_artist: "Radiohead",
      artist: "Radiohead",
      album: "OK Computer",
      year: 1997,
      genre: "Alternative Rock",
      track: 1,
      title: "Airbag",
    },
    {
      album_artist: "Radiohead",
      artist: "Radiohead",
      album: "OK Computer",
      year: 1997,
      genre: "Alternative Rock",
      track: 2,
      title: "Paranoid Android",
    },
    {
      album_artist: "Daft Punk",
      artist: "Daft Punk",
      album: "Discovery",
      year: 2001,
      genre: "Electronic",
      track: 1,
      title: "One More Time",
    },
    {
      album_artist: "Daft Punk",
      artist: "Daft Punk",
      album: "Aerodynamic",
      year: 2001,
      genre: "Electronic",
      title: "Aerodynamic (Remix)",
    },
    {
      album_artist: "Pink Floyd",
      artist: "Pink Floyd",
      album: "The Wall",
      year: 1979,
      genre: "Rock",
      disc: 1,
      track: 1,
      title: "In The Flesh?",
    },
    {
      album_artist: "Pink Floyd",
      artist: "Pink Floyd",
      album: "The Wall",
      year: 1979,
      genre: "Rock",
      disc: 2,
      disc_subtitle: "Side Three",
      track: 1,
      title: "Hey You",
    },
  ];

  interface PreviewTreeNode {
    name: string;
    isFile: boolean;
    children: PreviewTreeNode[];
  }

  function buildPreviewTree(expandedPaths: string[]): PreviewTreeNode[] {
    const roots: PreviewTreeNode[] = [];
    for (const expanded of expandedPaths) {
      const parts = expanded.split(/[/\\]/).filter((p) => p.trim() !== "");
      if (parts.length === 0) continue;

      let siblings = roots;
      parts.forEach((part, idx) => {
        const isFile = idx === parts.length - 1;
        const name = isFile ? `${part}.mp3` : part;
        let node = siblings.find((n) => n.name === name && n.isFile === isFile);
        if (!node) {
          node = { name, isFile, children: [] };
          siblings.push(node);
        }
        siblings = node.children;
      });
    }
    return roots;
  }

  let previewTree = $state<PreviewTreeNode[]>([]);
  $effect(() => {
    const tpl = value;
    let stale = false;
    invoke<string[]>("expand_template_samples", { template: tpl, samples: PREVIEW_SAMPLES })
      .then((paths) => {
        if (!stale && Array.isArray(paths)) previewTree = buildPreviewTree(paths);
      })
      .catch((e) => console.error("Failed to expand template preview:", e));
    return () => {
      stale = true;
    };
  });
</script>

{#snippet previewTreeNode(node: PreviewTreeNode)}
  <div
    class="flex items-center gap-1.5 py-0.5 {node.isFile
      ? 'text-brand-text-secondary'
      : 'text-brand-text-primary font-medium'}"
  >
    {#if node.isFile}
      <Music class="w-3 h-3 shrink-0 text-brand-text-secondary" />
    {:else}
      <Folder class="w-3 h-3 shrink-0 text-brand-accent-text/80" />
    {/if}
    <span class="truncate font-mono text-[11px]">{node.name}</span>
  </div>
  {#if node.children.length > 0}
    <div class="ps-4 border-s border-brand-border/40 ms-1.5">
      {#each node.children as child (child.name + child.isFile)}
        {@render previewTreeNode(child)}
      {/each}
    </div>
  {/if}
{/snippet}

<div class="space-y-4 @container">
  <div class="grid grid-cols-1 @xl:grid-cols-3 gap-3">
    {#each presets as item (item.id)}
      <button
        type="button"
        onclick={() => selectPreset(item.id)}
        aria-labelledby="{inputId}-preset-{item.id}-label"
        aria-describedby="{inputId}-preset-{item.id}-outline"
        class={presetCardClass(activePresetId === item.id)}
      >
        <span
          id="{inputId}-preset-{item.id}-label"
          class="font-semibold text-sm text-brand-text-primary block"
        >
          {i18n.t(item.labelKey)}
        </span>
        <span id="{inputId}-preset-{item.id}-outline" class="block mt-1.5 text-[11px]">
          <PresetOutline preset={item} />
        </span>
      </button>
    {/each}
    <button
      type="button"
      onclick={() => selectPreset("custom")}
      aria-label={i18n.t("organizer.presetCustom")}
      class={presetCardClass(activePresetId === "custom")}
    >
      <span class="font-semibold text-sm text-brand-text-primary block">
        {i18n.t("organizer.presetCustom")}
      </span>
      <span class="text-[11px] text-brand-text-secondary block mt-1.5">
        {i18n.t("organizer.presetCustomHint")}
      </span>
    </button>
  </div>

  {#if activePresetId === "custom"}
    <div>
      <label for={inputId} class="font-semibold text-brand-text-primary block mb-1.5">
        {i18n.t("organizer.templateLabel")}
      </label>

      <TemplateInput id={inputId} {value} {onchange} />
    </div>
  {/if}

  <div>
    <span class="label-small text-brand-text-secondary">
      {i18n.t("organizer.templateSampleOutputLabel")}
    </span>
    <div
      class="mt-1.5 bg-brand-main/50 border border-brand-border/60 rounded-xl p-3 max-h-40 overflow-y-auto"
    >
      {#each previewTree as node (node.name + node.isFile)}
        {@render previewTreeNode(node)}
      {/each}
    </div>
  </div>
</div>
