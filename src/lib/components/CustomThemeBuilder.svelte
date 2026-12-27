<!--
  @component
  Makes a new custom theme, or edits `theme`. The colours preview on the whole app as they change,
  and the active theme comes back when the builder closes. `onclose` follows Save and Cancel.
-->
<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import {
    themeStore,
    withReadableText,
    type Theme,
    type ThemeColors,
  } from "../stores/theme.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import Button from "./Button.svelte";
  import Input from "./Input.svelte";
  import { ArrowCounterClockwiseIcon as RotateCcw, PaletteIcon as Palette } from "phosphor-svelte";

  let { theme, onclose }: { theme?: Theme; onclose: () => void } = $props();

  const COLOR_FIELDS: { key: keyof ThemeColors; label: string; hint: string }[] = [
    { key: "bg-main", label: "settings.mainViewLabel", hint: "settings.mainViewDescription" },
    { key: "bg-sidebar", label: "settings.sidebarLabel", hint: "settings.sidebarDescription" },
    {
      key: "bg-playerbar",
      label: "settings.playerBarLabel",
      hint: "settings.playerBarDescription",
    },
    { key: "color-accent", label: "settings.accentLabel", hint: "settings.accentDescription" },
    {
      key: "color-accent-hover",
      label: "settings.accentHoverLabel",
      hint: "settings.accentHoverDescription",
    },
    { key: "color-border", label: "settings.bordersLabel", hint: "settings.bordersDescription" },
  ];

  const initialColors = (): ThemeColors => ({ ...(theme?.colors ?? themeStore.resolvedColors) });

  // Seeded once: the parent remounts the builder for another theme.
  let name = $state(untrack(() => theme?.name ?? ""));
  let colors = $state<ThemeColors>(untrack(initialColors));

  let nameEl = $state<HTMLElement>();
  $effect(() => nameEl?.scrollIntoView?.({ block: "nearest" }));

  $effect(() => {
    themeStore.applyThemeColorsPreview(withReadableText({ ...colors }));
  });

  onDestroy(() => {
    themeStore.applyActiveTheme();
  });

  async function save() {
    const trimmed = name.trim();
    if (trimmed === "") {
      toastStore.show(i18n.t("settings.enterThemeNameAlert"));
      return;
    }
    await themeStore.addCustomTheme({
      id: theme?.id ?? "custom-" + trimmed.toLowerCase().replace(/[^a-z0-9]/g, "-"),
      name: trimmed,
      colors: withReadableText(colors),
      isCustom: true,
    });
    onclose();
  }
</script>

<div
  bind:this={nameEl}
  class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-5 @container"
>
  <div class="flex items-center gap-3 border-b border-brand-border pb-3">
    <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
      <Palette class="w-5 h-5" />
    </div>
    <h4 class="font-bold text-sm text-brand-text-primary">
      {theme
        ? i18n.t("settings.editingThemeTitle", { name: theme.name })
        : i18n.t("settings.customThemeBuilderTitle")}
    </h4>
  </div>

  <div class="flex flex-col @xl:flex-row gap-4 @xl:items-end justify-between">
    <div class="flex flex-col gap-1.5 flex-1 max-w-sm">
      <label for="theme-name-input" class="text-xs text-brand-text-secondary font-semibold">
        {i18n.t("settings.themeNameLabel")}
      </label>
      <Input
        id="theme-name-input"
        type="text"
        bind:value={name}
        placeholder={i18n.t("settings.themeNamePlaceholder")}
        size="md"
        class="w-full"
      />
    </div>
    <Button
      onclick={() => (colors = initialColors())}
      variant="secondary"
      size="sm"
      class="shrink-0 h-9"
    >
      <RotateCcw class="w-4 h-4 text-brand-accent-text" />
      {i18n.t("settings.importColors")}
    </Button>
  </div>

  <div class="grid grid-cols-1 @md:grid-cols-2 @2xl:grid-cols-3 gap-x-6 gap-y-5 pt-2">
    {#each COLOR_FIELDS as { key, label, hint } (key)}
      <div class="flex items-center gap-3 min-w-0">
        <div
          class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
        >
          <input
            type="color"
            aria-label={i18n.t(label)}
            bind:value={colors[key]}
            class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
          />
          <input
            type="text"
            aria-label={i18n.t(label)}
            bind:value={colors[key]}
            maxlength="7"
            class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
          />
        </div>
        <div class="flex flex-col min-w-0">
          <span class="text-xs font-semibold text-brand-text-primary leading-snug">
            {i18n.t(label)}
          </span>
          <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
            {i18n.t(hint)}
          </span>
        </div>
      </div>
    {/each}
  </div>

  <div class="flex flex-wrap items-center gap-3 pt-3 border-t border-brand-border">
    <Button onclick={save} variant="primary" size="sm">
      {theme ? i18n.t("settings.saveChanges") : i18n.t("settings.saveCustom")}
    </Button>
    <Button onclick={onclose} variant="secondary" size="sm">
      {i18n.t("settings.cancel")}
    </Button>
  </div>
</div>
