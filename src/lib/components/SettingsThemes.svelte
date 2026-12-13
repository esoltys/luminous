<script lang="ts">
  import {
    themeStore,
    PREDEFINED_THEMES,
    LUMINOUS_DARK_COLORS,
    LUMINOUS_LIGHT_COLORS,
    withReadableText,
    type ThemeColors,
    type Theme,
  } from "../stores/theme.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { prefs, type CardCoverStyle } from "../stores/prefs.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { onDestroy } from "svelte";
  import Button from "./Button.svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";
  import Input from "./Input.svelte";
  import AddonThemesSection from "./AddonThemesSection.svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import {
    PaletteIcon as Palette,
    TrashIcon as Trash2,
    ArrowCounterClockwiseIcon as RotateCcw,
    SunIcon as Sun,
    MoonIcon as Moon,
    SlidersHorizontalIcon as SlidersHorizontal,
    FolderOpenIcon as FolderInput,
    ExportIcon as FileOutput,
    SparkleIcon,
    StackIcon,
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

  let cardCoverStyleOptions = $derived<
    { value: CardCoverStyle; icon: typeof SparkleIcon; label: string }[]
  >([
    {
      value: "dynamic",
      icon: SparkleIcon,
      label: i18n.t("settings.cardCoverDynamic", {}, "Dynamic cover"),
    },
    {
      value: "stack",
      icon: StackIcon,
      label: i18n.t("settings.cardCoverStack", {}, "Cover stack"),
    },
  ]);

  let editingThemeId = $state<string | null>(null);

  let newThemeName = $state("");
  let customColors = $state<ThemeColors>({ ...LUMINOUS_DARK_COLORS });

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
      return themeStore.resolvedColors;
    }
    return theme.colors;
  }

  function loadActiveThemeColors() {
    if (editingTheme) {
      customColors = { ...editingTheme.colors };
    } else {
      customColors = { ...themeStore.resolvedColors };
    }
  }

  let isUserEditingBuilder = $state(false);

  // Pre-fill theme builder with current active theme colors on mount and
  // updates — skipped while editing an existing custom theme, since that
  // case is seeded from the theme being edited instead (below).
  $effect(() => {
    const colors = themeStore.resolvedColors;
    if (!editingThemeId && !isUserEditingBuilder) {
      customColors = { ...colors };
    }
  });

  let editingTheme = $derived(themeStore.customThemes.find((t) => t.id === editingThemeId));

  // Seed the builder (Simple and Advanced share this same customColors/
  // newThemeName state) from the theme being edited whenever Edit is clicked.
  $effect(() => {
    if (editingTheme) {
      newThemeName = editingTheme.name;
      customColors = { ...editingTheme.colors };
      isUserEditingBuilder = true;
    }
  });

  $effect(() => {
    if (customColors && (isUserEditingBuilder || editingThemeId !== null)) {
      // deep read to trigger reactivity
      const _ =
        customColors["bg-main"] +
        customColors["bg-sidebar"] +
        customColors["bg-playerbar"] +
        customColors["color-accent"] +
        customColors["color-accent-hover"] +
        customColors["color-border"];
      themeStore.applyThemeColorsPreview(withReadableText(customColors));
    }
  });

  // Revert to the actually-active theme when this tab is left (unmounted on
  // tab switch) or the app closes while it's open.
  onDestroy(() => {
    themeStore.applyActiveTheme();
  });

  async function saveCustomTheme() {
    if (newThemeName.trim() === "") {
      toastStore.show(i18n.t("settings.enterThemeNameAlert"));
      return;
    }

    if (editingThemeId) {
      await themeStore.addCustomTheme({
        id: editingThemeId,
        name: newThemeName.trim(),
        colors: withReadableText(customColors),
        isCustom: true,
      });
      editingThemeId = null;
      isUserEditingBuilder = false;
    } else {
      const id = "custom-" + newThemeName.toLowerCase().replace(/[^a-z0-9]/g, "-");
      await themeStore.addCustomTheme({
        id,
        name: newThemeName.trim(),
        colors: withReadableText(customColors),
        isCustom: true,
      });
      newThemeName = "";
      isUserEditingBuilder = false;
    }
  }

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
      console.error("Failed to import theme:", err);
      toastStore.show(i18n.t("settings.themeImportError", { error: String(err) }));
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
      console.error("Failed to export theme:", err);
      toastStore.show(i18n.t("settings.themeExportError", { error: String(err) }));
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

    <div
      class="flex flex-col @lg:flex-row @lg:items-center justify-between gap-3 py-3 px-4 rounded-xl bg-brand-main/50 border border-brand-border/60"
    >
      <div class="space-y-0.5 min-w-0">
        <span class="font-semibold text-sm text-brand-text-primary">
          {i18n.t("settings.cardCoverStyleLabel", {}, "Card covers")}
        </span>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t(
            "settings.cardCoverStyleDescription",
            {},
            "Choose between generated dynamic covers and album cover stacks for playlists.",
          )}
        </p>
      </div>
      <SegmentedToggle
        size="sm"
        options={cardCoverStyleOptions}
        value={prefs.cardCoverStyle}
        onchange={(style) => prefs.setCardCoverStyle(style)}
        ariaLabel={i18n.t("settings.cardCoverStyleLabel", {}, "Card covers")}
        class="shrink-0"
      />
    </div>

    <div>
      <h4 class="label-heading text-brand-text-secondary mb-3">
        {i18n.t("settings.dynamicThemes", {}, "Dynamic themes")}
      </h4>
      <div class="grid grid-cols-1 @xl:grid-cols-2 gap-4">
        {#each DYNAMIC_THEMES as theme}
          {@const previewColors = getPreviewColors(theme)}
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
                value={themeStore.colorSchemeMode}
                onchange={(mode) => themeStore.setColorSchemeMode(mode)}
                ariaLabel={i18n.t("settings.selectColorScheme", {}, "Select theme")}
                class="w-full z-10"
              />
            {/if}
            <!-- Miniature colors preview matching 1-6 Theme Builder archetype order -->
            <div
              class="flex gap-0.5 w-full h-8 rounded-lg overflow-hidden border border-brand-border/40 bg-black/10"
            >
              <div
                class="flex-1"
                style="background-color: {previewColors['bg-main']}"
                title={i18n.t("settings.mainViewLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['bg-sidebar']}"
                title={i18n.t("settings.sidebarLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['bg-playerbar']}"
                title={i18n.t("settings.playerBarLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['color-accent']}"
                title={i18n.t("settings.accentLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['color-accent-hover']}"
                title={i18n.t("settings.accentHoverLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['color-border']}"
                title={i18n.t("settings.bordersLabel")}
              ></div>
            </div>
            {#if theme.id === "dynamic-artwork"}
              <span class="text-xs text-brand-text-secondary leading-relaxed">
                {i18n.t(
                  "settings.luminousFootnote",
                  {},
                  "Colors shift to match whatever album art is playing now",
                )}
              </span>
            {:else if theme.id === "system"}
              <span class="text-xs text-brand-text-secondary leading-relaxed">
                {i18n.t(
                  "settings.systemFootnote",
                  {},
                  "Switches between light and dark to match your OS",
                )}
              </span>
            {/if}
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
          {@const previewColors = getPreviewColors(theme)}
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
            <!-- Miniature colors preview matching 1-6 Theme Builder archetype order -->
            <div
              class="flex gap-0.5 w-full h-8 rounded-lg overflow-hidden border border-brand-border/40 bg-black/10"
            >
              <div
                class="flex-1"
                style="background-color: {previewColors['bg-main']}"
                title={i18n.t("settings.mainViewLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['bg-sidebar']}"
                title={i18n.t("settings.sidebarLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['bg-playerbar']}"
                title={i18n.t("settings.playerBarLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['color-accent']}"
                title={i18n.t("settings.accentLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['color-accent-hover']}"
                title={i18n.t("settings.accentHoverLabel")}
              ></div>
              <div
                class="flex-1"
                style="background-color: {previewColors['color-border']}"
                title={i18n.t("settings.bordersLabel")}
              ></div>
            </div>
          </button>
        {/each}
      </div>
    </div>

    {#if themeStore.customThemes.length > 0}
      <div>
        <div class="flex items-center justify-between mb-3">
          <h3 class="label-heading text-brand-text-secondary">
            {i18n.t("settings.customThemes")}
          </h3>
          <Button onclick={handleImportTheme} variant="secondary" size="sm" class="h-7 text-xs">
            <FolderInput class="w-3.5 h-3.5 text-brand-accent-text" />
            {i18n.t("settings.importThemeBtn")}
          </Button>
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
              <!-- Miniature colors preview matching 1-6 Theme Builder archetype order -->
              <div
                class="flex gap-0.5 w-full h-8 rounded-lg overflow-hidden border border-brand-border/40 bg-black/10"
              >
                <div
                  class="flex-1"
                  style="background-color: {theme.colors['bg-main']}"
                  title={i18n.t("settings.mainViewLabel")}
                ></div>
                <div
                  class="flex-1"
                  style="background-color: {theme.colors['bg-sidebar']}"
                  title={i18n.t("settings.sidebarLabel")}
                ></div>
                <div
                  class="flex-1"
                  style="background-color: {theme.colors['bg-playerbar']}"
                  title={i18n.t("settings.playerBarLabel")}
                ></div>
                <div
                  class="flex-1"
                  style="background-color: {theme.colors['color-accent']}"
                  title={i18n.t("settings.accentLabel")}
                ></div>
                <div
                  class="flex-1"
                  style="background-color: {theme.colors['color-accent-hover']}"
                  title={i18n.t("settings.accentHoverLabel")}
                ></div>
                <div
                  class="flex-1"
                  style="background-color: {theme.colors['color-border']}"
                  title={i18n.t("settings.bordersLabel")}
                ></div>
              </div>
              <div class="flex items-center gap-1.5 w-full mt-auto">
                <button
                  onclick={(e) => {
                    e.stopPropagation();
                    editingThemeId = theme.id;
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
    {/if}
  </div>

  <div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-5 @container">
    <div class="flex items-center justify-between border-b border-brand-border pb-3">
      <div class="flex items-center gap-3">
        <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
          <Palette class="w-5 h-5" />
        </div>
        <h4 class="font-bold text-sm text-brand-text-primary">
          {editingTheme
            ? i18n.t("settings.editingThemeTitle", { name: editingTheme.name })
            : i18n.t("settings.customThemeBuilderTitle")}
        </h4>
      </div>
      <div class="flex items-center gap-2">
        <Button onclick={handleImportTheme} variant="secondary" size="sm" class="h-8 text-xs">
          <FolderInput class="w-3.5 h-3.5 text-brand-accent-text" />
          {i18n.t("settings.importThemeBtn")}
        </Button>
        {#if editingThemeId}
          <Button
            onclick={() => {
              editingThemeId = null;
              isUserEditingBuilder = false;
              themeStore.applyActiveTheme();
            }}
            variant="secondary"
            size="sm"
          >
            {i18n.t("settings.cancel")}
          </Button>
        {/if}
      </div>
    </div>

    <div class="space-y-5">
      <div class="flex flex-col @xl:flex-row gap-4 @xl:items-end justify-between">
        <div class="flex flex-col gap-1.5 flex-1 max-w-sm">
          <label for="theme-name-input" class="text-xs text-brand-text-secondary font-semibold">
            {i18n.t("settings.themeNameLabel")}
          </label>
          <Input
            id="theme-name-input"
            type="text"
            bind:value={newThemeName}
            placeholder={i18n.t("settings.themeNamePlaceholder")}
            size="md"
            class="w-full"
          />
        </div>
        <Button onclick={loadActiveThemeColors} variant="secondary" size="sm" class="shrink-0 h-9">
          <RotateCcw class="w-4 h-4 text-brand-accent-text" />
          {i18n.t("settings.importColors")}
        </Button>
      </div>

      <div class="grid grid-cols-1 @md:grid-cols-2 @2xl:grid-cols-3 gap-x-6 gap-y-5 pt-2">
        <!-- Dark Muted (Main Background) -->
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
          >
            <input
              type="color"
              bind:value={customColors["bg-main"]}
              class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
            />
            <input
              type="text"
              bind:value={customColors["bg-main"]}
              maxlength="7"
              class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
            />
          </div>
          <div class="flex flex-col min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary leading-snug">
              {i18n.t("settings.mainViewLabel")}
            </span>
            <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
              {i18n.t("settings.mainViewDescription")}
            </span>
          </div>
        </div>

        <!-- Dark Vibrant (Sidebar Background) -->
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
          >
            <input
              type="color"
              bind:value={customColors["bg-sidebar"]}
              class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
            />
            <input
              type="text"
              bind:value={customColors["bg-sidebar"]}
              maxlength="7"
              class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
            />
          </div>
          <div class="flex flex-col min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary leading-snug">
              {i18n.t("settings.sidebarLabel")}
            </span>
            <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
              {i18n.t("settings.sidebarDescription")}
            </span>
          </div>
        </div>

        <!-- Light Muted (Player Bar Background) -->
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
          >
            <input
              type="color"
              bind:value={customColors["bg-playerbar"]}
              class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
            />
            <input
              type="text"
              bind:value={customColors["bg-playerbar"]}
              maxlength="7"
              class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
            />
          </div>
          <div class="flex flex-col min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary leading-snug">
              {i18n.t("settings.playerBarLabel")}
            </span>
            <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
              {i18n.t("settings.playerBarDescription")}
            </span>
          </div>
        </div>

        <!-- Vibrant (Accent Color) -->
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
          >
            <input
              type="color"
              bind:value={customColors["color-accent"]}
              class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
            />
            <input
              type="text"
              bind:value={customColors["color-accent"]}
              maxlength="7"
              class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
            />
          </div>
          <div class="flex flex-col min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary leading-snug">
              {i18n.t("settings.accentLabel")}
            </span>
            <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
              {i18n.t("settings.accentDescription")}
            </span>
          </div>
        </div>

        <!-- Light Vibrant (Accent Hover Color) -->
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
          >
            <input
              type="color"
              bind:value={customColors["color-accent-hover"]}
              class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
            />
            <input
              type="text"
              bind:value={customColors["color-accent-hover"]}
              maxlength="7"
              class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
            />
          </div>
          <div class="flex flex-col min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary leading-snug">
              {i18n.t("settings.accentHoverLabel")}
            </span>
            <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
              {i18n.t("settings.accentHoverDescription")}
            </span>
          </div>
        </div>

        <!-- Muted (Border Color) -->
        <div class="flex items-center gap-3 min-w-0">
          <div
            class="flex items-center rounded border border-brand-border bg-brand-main overflow-hidden shrink-0"
          >
            <input
              type="color"
              bind:value={customColors["color-border"]}
              class="w-9 h-9 bg-transparent border-none shrink-0 cursor-pointer"
            />
            <input
              type="text"
              bind:value={customColors["color-border"]}
              maxlength="7"
              class="w-16 h-9 px-2 text-[11px] bg-transparent text-brand-text-primary outline-none font-mono code-caps"
            />
          </div>
          <div class="flex flex-col min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary leading-snug">
              {i18n.t("settings.bordersLabel")}
            </span>
            <span class="text-[10px] text-brand-text-secondary font-medium leading-tight">
              {i18n.t("settings.bordersDescription")}
            </span>
          </div>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-3 pt-3 border-t border-brand-border">
        <Button onclick={saveCustomTheme} variant="primary" size="sm">
          {editingThemeId ? i18n.t("settings.saveChanges") : i18n.t("settings.saveCustom")}
        </Button>
      </div>
    </div>
  </div>
</div>
