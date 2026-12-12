<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { picardStore } from "../../stores/picard.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import { isWindows } from "../../platform";
  import LinkButton from "../LinkButton.svelte";
  import Toggle from "../Toggle.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
  import ExternalToolLocation from "./ExternalToolLocation.svelte";
  import { picardStatus } from "./integrationStatus";

  const t = (key: string, params?: Record<string, string>) => i18n.t(key, params ?? {});
  const status = $derived(picardStatus(t, picardStore.available));
  const labels = $derived({
    customPath: i18n.t("picard.customPathLabel"),
    placeholder: i18n.t(
      isWindows ? "picard.customPathPlaceholder" : "picard.customPathPlaceholderLinux",
    ),
    browse: i18n.t("picard.browseBtn"),
    recheck: i18n.t("picard.recheckTooltip"),
    executableFilter: i18n.t("settings.picardExecutableFilter"),
  });
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    <LinkButton
      tone="accent"
      inline
      onclick={() => openExternalUrl("https://picard.musicbrainz.org")}
    >
      MusicBrainz Picard
    </LinkButton>
    {i18n.t("picard.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionPlaylists")}>
    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("picard.missingPlaylistLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary">{i18n.t("picard.missingPlaylistHint")}</p>
      </div>
      <Toggle
        checked={picardStore.missingPlaylistEnabled}
        onchange={(v) => picardStore.setMissingPlaylistEnabled(v)}
        label={i18n.t("picard.missingPlaylistLabel")}
      />
    </div>
  </SettingsDetailSection>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionLocation")}>
    <ExternalToolLocation
      store={picardStore}
      settingKey="picard_path"
      inputId="picard-custom-path-input"
      {status}
      {labels}
    />
  </SettingsDetailSection>
</div>
