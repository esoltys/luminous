<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { scrobblerStore } from "../../stores/scrobbler.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
  import SettingsStatusLine from "../SettingsStatusLine.svelte";
  import Toggle from "../Toggle.svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import { discordStatus } from "./integrationStatus";

  // The same mapping the overview card and the modal subtitle use, so the three never drift.
  const status = $derived(
    discordStatus((key, params) => i18n.t(key, params ?? {}), {
      enabled: scrobblerStore.discordEnabled,
      status: scrobblerStore.discordStatus,
    }),
  );
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    <span class="text-brand-text-primary font-medium">Discord Rich Presence</span>
    {" "}{i18n.t("discord.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionPresence")}>
    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("discord.enableLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary">{i18n.t("discord.enableHint")}</p>
      </div>
      <Toggle
        checked={scrobblerStore.discordEnabled}
        onchange={(v) => scrobblerStore.setDiscordEnabled(v)}
        label={i18n.t("discord.enableLabel")}
      />
    </div>

    {#if scrobblerStore.discordEnabled}
      <div class="flex items-center justify-between gap-3">
        <SettingsStatusLine {status} />
        <IconActionButton
          variant="outlined"
          size="sm"
          onclick={() => scrobblerStore.checkDiscordStatus()}
          disabled={scrobblerStore.isCheckingDiscord}
          title={i18n.t("discord.recheckTooltip", {}, "Check Discord connection status")}
        >
          {#snippet icon()}
            <RefreshCw
              class="w-3.5 h-3.5 {scrobblerStore.isCheckingDiscord ? 'animate-spin' : ''}"
            />
          {/snippet}
        </IconActionButton>
      </div>

      <div class="settings-inset flex flex-col gap-3">
        <div class="flex items-center justify-between gap-4">
          <div class="flex flex-col gap-0.5 min-w-0">
            <span class="text-sm font-medium text-brand-text-primary">
              {i18n.t("discord.showAlbumLabel")}
            </span>
            <p class="text-xs text-brand-text-secondary">{i18n.t("discord.showAlbumHint")}</p>
          </div>
          <Toggle
            checked={scrobblerStore.discordShowAlbum}
            onchange={(v) => scrobblerStore.setDiscordShowAlbum(v)}
            label={i18n.t("discord.showAlbumLabel")}
          />
        </div>

        <div class="flex items-center justify-between gap-4">
          <div class="flex flex-col gap-0.5 min-w-0">
            <span class="text-sm font-medium text-brand-text-primary">
              {i18n.t("discord.showTimeLabel")}
            </span>
            <p class="text-xs text-brand-text-secondary">{i18n.t("discord.showTimeHint")}</p>
          </div>
          <Toggle
            checked={scrobblerStore.discordShowTime}
            onchange={(v) => scrobblerStore.setDiscordShowTime(v)}
            label={i18n.t("discord.showTimeLabel")}
          />
        </div>
      </div>
    {/if}
  </SettingsDetailSection>
</div>
