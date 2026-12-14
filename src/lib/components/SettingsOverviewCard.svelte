<!--
  @component
  Overview card for one service or source type on a Settings tab: a logo tile, the title, a short
  blurb, a one-line status, and an optional footer badge. Clicking it opens that service's
  `SettingsDetailModal`. The status is passed in (see `SettingsCardStatus`), so the same object
  can feed the modal subtitle.
  The `icon` snippet renders only the logo or glyph; the card draws the 40px tile around it.
  Lay cards out with the `settings-card-grid` utility.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { CaretRightIcon as CaretRight } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import CardShell from "./CardShell.svelte";
  import SettingsStatusLine from "./SettingsStatusLine.svelte";
  import type { SettingsCardStatus } from "./settingsCards";

  interface Props {
    title: string;
    blurb: string;
    status: SettingsCardStatus;
    icon: Snippet;
    badge?: string;
    /** Accessible name of the card's button; defaults to "{title} settings…". Pass one when the title already says "settings". */
    label?: string;
    disabled?: boolean;
    onclick?: (e: MouseEvent) => void;
  }

  let { title, blurb, status, icon, badge, label, disabled = false, onclick }: Props = $props();
</script>

<CardShell
  label={label ?? i18n.t("settingsCards.openSettings", { title })}
  {disabled}
  {onclick}
  class="bg-brand-sidebar border border-brand-border/45 rounded-xl p-4 flex flex-col gap-3 text-start ring-inset transition-shadow duration-200 ease-[ease] {disabled
    ? 'opacity-50'
    : 'hover:ring-2 hover:ring-brand-accent'}"
>
  <div class="flex items-center gap-3 min-w-0">
    <div
      class="w-10 h-10 shrink-0 rounded-lg bg-brand-main flex items-center justify-center overflow-hidden"
    >
      {@render icon()}
    </div>
    <span class="flex-1 min-w-0 text-sm font-semibold text-brand-text-primary break-words">
      {title}
    </span>
    <CaretRight
      class="w-4 h-4 shrink-0 text-brand-text-secondary rtl:rotate-180"
      aria-hidden="true"
    />
  </div>
  <p class="text-xs text-brand-text-secondary line-clamp-2">{blurb}</p>
  <div class="mt-auto flex items-center justify-between gap-2 min-w-0">
    <div class="min-w-0">
      <SettingsStatusLine {status} />
    </div>
    {#if badge}
      <span
        class="shrink-0 rounded-full border border-brand-border/45 bg-brand-main px-2 py-0.5 text-[11px] font-medium text-brand-text-secondary"
      >
        {badge}
      </span>
    {/if}
  </div>
</CardShell>
