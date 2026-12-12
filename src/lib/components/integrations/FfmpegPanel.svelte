<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { ffmpegStore } from "../../stores/ffmpeg.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import { isWindows } from "../../platform";
  import LinkButton from "../LinkButton.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
  import ExternalToolLocation from "./ExternalToolLocation.svelte";
  import { ffmpegStatus } from "./integrationStatus";

  const t = (key: string, params?: Record<string, string>) => i18n.t(key, params ?? {});
  const status = $derived(ffmpegStatus(t, ffmpegStore));
  const labels = $derived({
    customPath: i18n.t("ffmpeg.customPathLabel"),
    placeholder: i18n.t(
      isWindows ? "ffmpeg.customPathPlaceholder" : "ffmpeg.customPathPlaceholderLinux",
    ),
    browse: i18n.t("ffmpeg.browseBtn"),
    recheck: i18n.t("ffmpeg.recheckTooltip"),
    executableFilter: i18n.t("settings.ffmpegExecutableFilter"),
  });
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    <LinkButton tone="accent" inline onclick={() => openExternalUrl("https://ffmpeg.org")}>
      FFmpeg
    </LinkButton>
    {i18n.t("ffmpeg.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionLocation")}>
    <ExternalToolLocation
      store={ffmpegStore}
      settingKey="ffmpeg_path"
      inputId="ffmpeg-custom-path-input"
      {status}
      {labels}
    />
  </SettingsDetailSection>
</div>
