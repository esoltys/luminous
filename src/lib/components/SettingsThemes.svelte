<script lang="ts">
  import CustomThemeBuilder from "./CustomThemeBuilder.svelte";
  import Plus from "./PlusIcon.svelte";
  import {
    themeStore,
    PREDEFINED_THEMES,
    LUMINOUS_DARK_COLORS,
    LUMINOUS_LIGHT_COLORS,
    type ThemeColors,
    type Theme,
  } from "../stores/theme.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { showError } from "../utils/actionError";
  import { toastStore } from "../stores/toast.svelte";
  import { playerStore } from "../stores/player.svelte";
  import Button from "./Button.svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";
  import ThemePreview from "./ThemePreview.svelte";
  import AddonThemesSection from "./AddonThemesSection.svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import {
    PaletteIcon as Palette,
    TrashIcon as Trash2,
    SunIcon as Sun,
    MoonIcon as Moon,
    SlidersHorizontalIcon as SlidersHorizontal,
    FolderOpenIcon as FolderInput,
    ExportIcon as FileOutput,
  } from "phosphor-svelte";

  const COLOR_SCHEME_MODES = ["light", "dark", "system"] as const;
  const COLOR_SCHEME_ICONS = { light: Sun, dark: Moon, system: SlidersHorizontal } as const;
  let colorSchemeOptions = $derived(
    COLOR_SCHEME_MODES.map((mode) => ({
      value: mode,
      icon: COLOR_SCHEME_ICONS[mode],
      label: i18n.t("settings.colorScheme" + mode.charAt(0).toUpperCase() + mode.slice(1)),
    })),
  );

  // A mode belongs to the System theme, so choosing one also selects that theme (#3330).
  function chooseColorScheme(mode: (typeof COLOR_SCHEME_MODES)[number]) {
    themeStore.setColorSchemeMode(mode);
    if (themeStore.activeThemeId !== "system") themeStore.setTheme("system");
  }

  // The builder is open only while a theme is being made or edited (#3332).
  let builder = $state<{ theme?: Theme } | null>(null);

  const DYNAMIC_THEMES = PREDEFINED_THEMES.filter(
    (t) => t.id === "dynamic-artwork" || t.id === "system",
  );
  const STATIC_PREDEFINED_THEMES = PREDEFINED_THEMES.filter(
    (t) => t.id !== "dynamic-artwork" && t.id !== "system",
  );

  // The System theme's live colors depend on the OS light/dark preference,
  // not the static (dark) preview baked into its PREDEFINED_THEMES entry —
  // use the current system scheme so its swatch matches what's on screen.
  function getPreviewColors(theme: Theme): ThemeColors {
    if (theme.id === "system") {
      return themeStore.effectiveColorScheme === "dark"
        ? LUMINOUS_DARK_COLORS
        : LUMINOUS_LIGHT_COLORS;
    }
    if (theme.id === "dynamic-artwork") {
      return themeStore.artworkThemeColors;
    }
    return theme.colors;
  }

  function getCaption(theme: Theme): string {
    if (theme.id === "system") return i18n.t("settings.systemFootnote");
    // Say why the swatches are the default palette rather than a cover's.
    if (!playerStore.currentSong) return i18n.t("settings.luminousIdleFootnote");
    if (!themeStore.artworkColors && !themeStore.isExtractingArtworkColors) {
      return i18n.t("settings.luminousNoArtFootnote");
    }
    return i18n.t("settings.luminousFootnote");
  }

  // The cover is shown only while the palette beside it was extracted from it.
  let paletteSong = $derived(themeStore.artworkColors ? playerStore.currentSong : undefined);

  async function handleImportTheme() {
    try {
      const selected = await open({
        multiple: false,
        title: i18n.t("settings.importTheme"),
        filters: [{ name: "Theme (*.json)", extensions: ["json"] }],
      });
      if (selected && typeof selected === "string") {
        const imported = await themeStore.importTheme(selected);
        toastStore.show(i18n.t("settings.themeImportSuccess", { name: imported.name }));
      }
    } catch (err) {
      showError(i18n.t("actionErrors.importTheme"), err);
    }
  }

  async function handleExportTheme(theme: Theme) {
    try {
      const savePath = await save({
        title: i18n.t("settings.exportTheme"),
        defaultPath: `${theme.name}.json`,
        filters: [{ name: "Theme (*.json)", extensions: ["json"] }],
      });
      if (savePath && typeof savePath === "string") {
        await themeStore.exportTheme(theme, savePath);
        toastStore.show(i18n.t("settings.themeExportSuccess", { name: theme.name }));
      }
    } catch (err) {
      showError(i18n.t("actionErrors.exportTheme"), err);
    }
  }
</script>

<div class="space-y-6">
  <div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-6">
    <div class="pb-1 flex justify-between items-center">
      <div class="flex items-center gap-3">
        <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
          <Palette class="w-5 h-5" />
        </div>
        <div class="space-y-1 min-w-0">
          <h3 class="font-bold text-sm text-brand-text-primary">{i18n.t("settings.tabThemes")}</h3>
          <p class="text-xs text-brand-text-secondary leading-relaxed">
            {i18n.t(
              "settings.themesSubtitle",
              {},
              "Customize the visual appearance and colours of Luminous.",
            )}
          </p>
        </div>
      </div>
    </div>

    <div>
      <h4 class="label-heading text-brand-text-secondary mb-3">
        {i18n.t("settings.dynamicThemes", {}, "Dynamic themes")}
      </h4>
      <div class="grid grid-cols-1 @xl:grid-cols-2 gap-4">
        {#each DYNAMIC_THEMES as theme}
          {const previewColors = $derived(getPreviewColors(theme))}
          <div
            class="bg-brand-main/50 border-2 rounded-xl p-4 flex flex-col items-start gap-3 text-start transition-colors duration-200 group hover:border-brand-accent/40 w-full relative {themeStore.activeThemeId ===
            theme.id
              ? 'border-brand-accent shadow-md shadow-brand-accent/5'
              : 'border-brand-border/60'}"
          >
            <!-- Stretched select control; the card itself carries no interactive role. -->
            <button
              type="button"
              onclick={() => themeStore.setTheme(theme.id)}
              aria-pressed={themeStore.activeThemeId === theme.id}
              aria-label={theme.isCustom
                ? theme.name
                : i18n.t("themes." + theme.id, {}, theme.name)}
              class="absolute inset-0 rounded-[10px] cursor-pointer"
            ></button>
            <div class="flex items-center justify-between w-full">
              <span class="font-semibold text-sm text-brand-text-primary flex items-center gap-1.5">
                {theme.isCustom ? theme.name : i18n.t("themes." + theme.id, {}, theme.name)}
              </span>
            </div>
            {#if theme.id === "system"}
              <SegmentedToggle
                size="sm"
                options={colorSchemeOptions}
                value={themeStore.activeThemeId === theme.id
                  ? themeStore.colorSchemeMode
                  : undefined}
                onchange={chooseColorScheme}
                ariaLabel={i18n.t("settings.selectColorScheme", {}, "Select theme")}
                class="w-full z-10"
              />
            {/if}
            <ThemePreview
              colors={previewColors}
              song={theme.id === "dynamic-artwork" ? paletteSong : undefined}
              caption={getCaption(theme)}
            />
          </div>
        {/each}
      </div>
    </div>

    <AddonThemesSection />

    <div>
      <h4 class="label-heading text-brand-text-secondary mb-3">
        {i18n.t("settings.predefinedThemes", {}, "Predefined themes")}
      </h4>
      <div class="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4">
        {#each STATIC_PREDEFINED_THEMES as theme}
          {const previewColors = $derived(getPreviewColors(theme))}
          <button
            onclick={() => themeStore.setTheme(theme.id)}
            class="bg-brand-main/50 border-2 rounded-xl p-3.5 flex flex-col items-start gap-3 text-start transition-colors duration-200 group hover:border-brand-accent/40 w-full overflow-hidden relative {themeStore.activeThemeId ===
            theme.id
              ? 'border-brand-accent shadow-md shadow-brand-accent/5'
              : 'border-brand-border/60'}"
          >
            <div class="flex items-center justify-between w-full">
              <span
                class="font-semibold text-sm text-brand-text-primary flex items-center gap-1.5 truncate"
              >
                {theme.isCustom ? theme.name : i18n.t("themes." + theme.id, {}, theme.name)}
              </span>
            </div>
            <ThemePreview colors={previewColors} />
          </button>
        {/each}
      </div>
    </div>

    <div>
      <div class="flex items-center justify-between mb-3">
        <h3 class="label-heading text-brand-text-secondary">
          {i18n.t("settings.customThemes")}
        </h3>
        <div class="flex flex-wrap items-center gap-2">
          <Button onclick={() => (builder = {})} variant="secondary" size="sm" class="h-7 text-xs">
            <Plus class="w-3.5 h-3.5 text-brand-accent-text" />
            {i18n.t("settings.newThemeBtn")}
          </Button>
          <Button onclick={handleImportTheme} variant="secondary" size="sm" class="h-7 text-xs">
            <FolderInput class="w-3.5 h-3.5 text-brand-accent-text" />
            {i18n.t("settings.importThemeBtn")}
          </Button>
        </div>
      </div>
      <div class="grid grid-cols-[repeat(auto-fill,minmax(160px,1fr))] gap-4">
        {#each themeStore.customThemes as theme}
          <div
            class="bg-brand-main/50 border-2 rounded-xl p-3.5 relative flex flex-col gap-3 text-start transition-colors w-full overflow-hidden {themeStore.activeThemeId ===
            theme.id
              ? 'border-brand-accent shadow-md shadow-brand-accent/5'
              : 'border-brand-border/60 hover:border-brand-border'}"
          >
            <!-- Stretched select control; the card itself carries no interactive role. -->
            <button
              type="button"
              onclick={() => themeStore.setTheme(theme.id)}
              aria-pressed={themeStore.activeThemeId === theme.id}
              aria-label={theme.name}
              class="absolute inset-0 rounded-[10px] cursor-pointer"
            ></button>
            <div class="flex items-center justify-between w-full">
              <span class="font-semibold text-sm text-brand-text-primary truncate">
                {theme.name}
              </span>
            </div>
            <ThemePreview colors={theme.colors} />
            <div class="flex items-center gap-1.5 w-full mt-auto">
              <button
                onclick={(e) => {
                  e.stopPropagation();
                  builder = { theme };
                }}
                class="flex-1 min-w-0 py-1 px-1.5 rounded text-xs font-semibold bg-brand-accent hover:bg-brand-accent-hover text-brand-accent-contrast transition-colors truncate text-center"
                title={i18n.t("settings.editTheme")}
              >
                {i18n.t("settings.editThemeShort")}
              </button>
              <button
                onclick={(e) => {
                  e.stopPropagation();
                  handleExportTheme(theme);
                }}
                class="p-1 shrink-0 rounded bg-brand-main hover:bg-brand-border text-brand-text-secondary hover:text-brand-text-primary border border-brand-border transition-colors flex items-center justify-center"
                title={i18n.t("settings.exportTheme")}
                aria-label={i18n.t("settings.exportTheme")}
              >
                <FileOutput class="w-3.5 h-3.5" />
              </button>
              <button
                onclick={(e) => {
                  e.stopPropagation();
                  if (builder?.theme?.id === theme.id) builder = null;
                  themeStore.deleteCustomTheme(theme.id);
                }}
                class="p-1 shrink-0 rounded bg-brand-main hover:bg-brand-text-primary/10 text-brand-text-secondary hover:text-brand-text-primary border border-brand-border hover:border-brand-text-secondary transition-colors flex items-center justify-center"
                title={i18n.t("settings.deleteTheme")}
                aria-label={i18n.t("settings.deleteTheme")}
              >
                <Trash2 class="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        {/each}
      </div>
    </div>
  </div>

  {#if builder}
    {#key builder.theme?.id}
      <CustomThemeBuilder theme={builder.theme} onclose={() => (builder = null)} />
    {/key}
  {/if}
</div>
