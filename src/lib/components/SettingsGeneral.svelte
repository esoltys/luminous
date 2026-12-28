<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { focusSettingToggle } from "../utils/focusSetting";
  import {
    prefs,
    type AutoPlaylistFamily,
    type RatingStyle,
    type SeekBarMode,
    type WeekStart,
    type WeekStartChoice,
    type DateFormat,
  } from "../stores/prefs.svelte";
  import { localeWeekStart } from "../utils/localeFormats";
  import { formatDayAs } from "../utils/formats";
  import LanguageSelect from "./LanguageSelect.svelte";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";
  import {
    GearIcon as Settings,
    SparkleIcon,
    BellIcon,
    CalendarBlankIcon as CalendarIcon,
  } from "phosphor-svelte";
  import {
    toastStore,
    NOTIFICATION_TYPES,
    notificationTypeLabel,
    notificationTypeHint,
    type NotificationPreference,
    BATCHABLE_TYPES,
    BATCH_WAIT_OPTIONS_S,
    batchWaitLabel,
    type BatchWaitSeconds,
  } from "../stores/toast.svelte";

  let detectTempoKeyEl: HTMLDivElement | undefined = $state();

  $effect(() => {
    if (navigationStore.consumeSettingsTarget("detect-tempo-key") && detectTempoKeyEl) {
      focusSettingToggle(detectTempoKeyEl);
    }
  });

  const SELECT_CLASS =
    "shrink-0 bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium disabled:opacity-50 disabled:hover:border-brand-border";

  // Label and hint keys are spelled out, not built from a suffix, so they stay greppable.
  const AUTO_PLAYLIST_FAMILIES: { family: AutoPlaylistFamily; label: string; hint: string }[] = [
    {
      family: "genre",
      label: "settings.autoPlaylistsGenre",
      hint: "settings.autoPlaylistsGenreHint",
    },
    {
      family: "decade",
      label: "settings.autoPlaylistsDecade",
      hint: "settings.autoPlaylistsDecadeHint",
    },
    {
      family: "artist_tag",
      label: "settings.autoPlaylistsArtistTag",
      hint: "settings.autoPlaylistsArtistTagHint",
    },
    {
      family: "bpm",
      label: "settings.autoPlaylistsBpm",
      hint: "settings.autoPlaylistsBpmHint",
    },
    {
      family: "language",
      label: "settings.autoPlaylistsLanguage",
      hint: "settings.autoPlaylistsLanguageHint",
    },
    {
      family: "country",
      label: "settings.autoPlaylistsCountry",
      hint: "settings.autoPlaylistsCountryHint",
    },
    {
      family: "daypart",
      label: "settings.autoPlaylistsDaypart",
      hint: "settings.autoPlaylistsDaypartHint",
    },
  ];

  // Today, so each date format is shown by example.
  const today = new Date();

  function weekStartLabel(day: WeekStart): string {
    if (day === "monday") return i18n.t("settings.weekStartMonday");
    if (day === "saturday") return i18n.t("settings.weekStartSaturday");
    return i18n.t("settings.weekStartSunday");
  }
</script>

<div class="bg-brand-sidebar border border-brand-border rounded-xl p-6">
  <div class="pb-3 flex items-center justify-between">
    <div class="flex items-center gap-3">
      <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
        <Settings class="w-5 h-5" />
      </div>
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">{i18n.t("settings.generalTitle")}</h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("settings.generalSubtitle", {}, "Choose your language and recommendations.")}
        </p>
      </div>
    </div>
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <label for="language-select" class="text-sm font-medium text-brand-text-primary">
        {i18n.t("settings.selectLanguage")}
      </label>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.uiLanguageHint")}</p>
    </div>
    <LanguageSelect
      id="language-select"
      class="shrink-0 bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
    />
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <label for="rating-style-select" class="text-sm font-medium text-brand-text-primary">
        {i18n.t("settings.ratingStyle")}
      </label>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.ratingStyleHint")}</p>
    </div>
    <Select
      id="rating-style-select"
      value={prefs.ratingStyle}
      onchange={(e) => prefs.setRatingStyle(e.currentTarget.value as RatingStyle)}
      class="shrink-0 bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
    >
      <option value="heart">{i18n.t("settings.ratingStyleHeart")}</option>
      <option value="stars">{i18n.t("settings.ratingStyleStars")}</option>
      <option value="both">{i18n.t("settings.ratingStyleBoth")}</option>
    </Select>
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <label for="seek-bar-select" class="text-sm font-medium text-brand-text-primary">
        {i18n.t("settings.seekBar")}
      </label>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.seekBarHint")}</p>
    </div>
    <Select
      id="seek-bar-select"
      value={prefs.seekBarMode}
      onchange={(e) => prefs.setSeekBarMode(e.currentTarget.value as SeekBarMode)}
      class="shrink-0 bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
    >
      <option value="waveform">{i18n.t("settings.seekBarWaveform")}</option>
      <option value="bands">{i18n.t("settings.seekBarBands")}</option>
    </Select>
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <span class="text-sm font-medium text-brand-text-primary">
        {i18n.t("settings.discoverEnabledLabel", {}, "Discover artists")}
      </span>
      <p class="text-xs text-brand-text-secondary text-pretty">
        {i18n.t(
          "settings.discoverEnabledHint",
          {},
          "Recommend artists outside your library on home and in the info sidebar.",
        )}
      </p>
    </div>
    <Toggle
      checked={prefs.discoverEnabled}
      onchange={(v) => prefs.setDiscoverEnabled(v)}
      label={i18n.t("settings.discoverEnabledLabel", {}, "Discover artists")}
    />
  </div>
</div>

<div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 mt-4">
  <div class="pb-3 flex items-center gap-3">
    <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
      <CalendarIcon class="w-5 h-5" />
    </div>
    <div class="space-y-1 min-w-0">
      <h3 class="font-bold text-sm text-brand-text-primary">{i18n.t("settings.formatsTitle")}</h3>
      <p class="text-xs text-brand-text-secondary leading-relaxed text-pretty">
        {i18n.t("settings.formatsSubtitle")}
      </p>
    </div>
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <label for="date-format-select" class="text-sm font-medium text-brand-text-primary">
        {i18n.t("settings.dateFormat")}
      </label>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.dateFormatHint")}</p>
    </div>
    <Select
      id="date-format-select"
      value={prefs.dateFormat}
      onchange={(e) => prefs.setDateFormat(e.currentTarget.value as DateFormat)}
      class={SELECT_CLASS}
    >
      <option value="default">
        {i18n.t("settings.formatDefault", {
          value: new Intl.DateTimeFormat(prefs.formatLocale).format(today),
        })}
      </option>
      {#each ["iso", "dmy", "mdy"] as const as format (format)}
        <option value={format}>{formatDayAs(today, format)}</option>
      {/each}
    </Select>
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <label for="week-start-select" class="text-sm font-medium text-brand-text-primary">
        {i18n.t("settings.weekStart")}
      </label>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.weekStartHint")}</p>
    </div>
    <Select
      id="week-start-select"
      value={prefs.weekStartChoice}
      onchange={(e) => prefs.setWeekStart(e.currentTarget.value as WeekStartChoice)}
      class={SELECT_CLASS}
    >
      <option value="default">
        {i18n.t("settings.formatDefault", {
          value: weekStartLabel(localeWeekStart(prefs.formatLocale)),
        })}
      </option>
      {#each ["sunday", "monday", "saturday"] as const as day (day)}
        <option value={day}>{weekStartLabel(day)}</option>
      {/each}
    </Select>
  </div>

  <div class="flex items-center justify-between gap-4 py-4">
    <div class="flex flex-col gap-0.5 min-w-0">
      <span class="text-sm font-medium text-brand-text-primary">{i18n.t("settings.hour24")}</span>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.hour24Hint")}</p>
    </div>
    <Toggle
      checked={prefs.hour24}
      onchange={(v) => prefs.setHour24(v)}
      label={i18n.t("settings.hour24")}
    />
  </div>
</div>

<div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 mt-4">
  <div class="pb-3 flex items-center gap-3">
    <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
      <BellIcon class="w-5 h-5" />
    </div>
    <div class="space-y-1 min-w-0">
      <h3 class="font-bold text-sm text-brand-text-primary">
        {i18n.t("notifications.settingsTitle")}
      </h3>
      <p class="text-xs text-brand-text-secondary leading-relaxed text-pretty">
        {i18n.t("notifications.settingsSubtitle")}
      </p>
    </div>
  </div>

  {#each NOTIFICATION_TYPES as type (type)}
    <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-4">
      <div class="flex flex-col gap-0.5 min-w-0 basis-60 grow">
        <label
          for="notification-preference-{type}"
          class="text-sm font-medium text-brand-text-primary"
        >
          {notificationTypeLabel(type)}
        </label>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {notificationTypeHint(type)}
        </p>
      </div>
      <div class="flex flex-wrap items-end gap-2 shrink-0 ms-auto">
        {#if BATCHABLE_TYPES.includes(type)}
          <div class="flex flex-col gap-1">
            <span class="text-xs text-brand-text-secondary" aria-hidden="true">
              {i18n.t("notifications.howOftenCaption")}
            </span>
            <Select
              id="notification-batch-wait-{type}"
              ariaLabel={i18n.t("notifications.batchWaitLabel", {
                type: notificationTypeLabel(type),
              })}
              value={String(toastStore.batchWaitFor(type))}
              disabled={toastStore.preferenceFor(type) === "off"}
              onchange={(e) =>
                toastStore.setBatchWait(type, Number(e.currentTarget.value) as BatchWaitSeconds)}
              class={SELECT_CLASS}
            >
              {#each BATCH_WAIT_OPTIONS_S as seconds (seconds)}
                <option value={String(seconds)}>{batchWaitLabel(seconds)}</option>
              {/each}
            </Select>
          </div>
        {/if}
        <div class="flex flex-col gap-1">
          <span class="text-xs text-brand-text-secondary" aria-hidden="true">
            {i18n.t("notifications.priorityCaption")}
          </span>
          <Select
            id="notification-preference-{type}"
            ariaLabel={i18n.t("notifications.priorityLabel", { type: notificationTypeLabel(type) })}
            value={toastStore.preferenceFor(type)}
            onchange={(e) =>
              toastStore.setPreference(type, e.currentTarget.value as NotificationPreference)}
            class={SELECT_CLASS}
          >
            <option value="default">{i18n.t("notifications.preferenceDefault")}</option>
            <option value="high">{i18n.t("notifications.preferenceHigh")}</option>
            <option value="low">{i18n.t("notifications.preferenceLow")}</option>
            <option value="off">{i18n.t("notifications.preferenceOff")}</option>
          </Select>
        </div>
      </div>
    </div>
  {/each}
</div>

<div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 mt-4">
  <div class="pb-3 flex items-center gap-3">
    <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
      <SparkleIcon class="w-5 h-5" />
    </div>
    <div class="space-y-1 min-w-0">
      <h3 class="font-bold text-sm text-brand-text-primary">
        {i18n.t("settings.autoPlaylistsTitle")}
      </h3>
      <p class="text-xs text-brand-text-secondary leading-relaxed text-pretty">
        {i18n.t("settings.autoPlaylistsSubtitle")}
      </p>
    </div>
  </div>

  {#each AUTO_PLAYLIST_FAMILIES as { family, label, hint } (family)}
    <div class="flex items-center justify-between gap-4 py-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">{i18n.t(label)}</span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t(hint)}
        </p>
      </div>
      <Toggle
        checked={prefs.autoPlaylists[family]}
        onchange={(v) => prefs.setAutoPlaylistFamily(family, v)}
        label={i18n.t(label)}
      />
    </div>

    {#if family === "bpm"}
      <div
        bind:this={detectTempoKeyEl}
        class="flex items-center justify-between gap-4 py-4 ms-6 ps-4 border-s border-brand-border"
      >
        <div class="flex flex-col gap-0.5 min-w-0">
          <span class="text-sm font-medium text-brand-text-primary">
            {i18n.t("settings.detectTempoKeyLabel")}
          </span>
          <p class="text-xs text-brand-text-secondary text-pretty">
            {i18n.t("settings.detectTempoKeyHint")}
          </p>
        </div>
        <Toggle
          checked={prefs.detectTempoAndKey}
          onchange={(v) => prefs.setDetectTempoAndKey(v)}
          label={i18n.t("settings.detectTempoKeyLabel")}
        />
      </div>
    {/if}
  {/each}
</div>
