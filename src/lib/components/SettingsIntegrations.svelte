<!--
  @component
  Settings → Integrations: an overview of every online service and local tool as a card with a
  one-line status. Clicking a card opens that integration's panel (`integrations/*Panel.svelte`)
  in a detail modal, so only one is open at a time. While offline the online cards stay visible
  but disabled.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { ffmpegStore } from "../stores/ffmpeg.svelte";
  import { musicbrainzStore } from "../stores/musicbrainz.svelte";
  import { scrobblerStore } from "../stores/scrobbler.svelte";
  import { fanartKeyStore } from "../stores/fanartKey.svelte";
  import Toggle from "./Toggle.svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import ListenBrainzPanel from "./integrations/ListenBrainzPanel.svelte";
  import LastfmPanel from "./integrations/LastfmPanel.svelte";
  import MusicBrainzPanel from "./integrations/MusicBrainzPanel.svelte";
  import FanartPanel from "./integrations/FanartPanel.svelte";
  import DiscordPanel from "./integrations/DiscordPanel.svelte";
  import PicardPanel from "./integrations/PicardPanel.svelte";
  import FfmpegPanel from "./integrations/FfmpegPanel.svelte";
  import {
    discordStatus,
    fanartStatus,
    ffmpegStatus,
    lastfmStatus,
    listenbrainzStatus,
    musicbrainzStatus,
    offlineStatus,
    picardStatus,
    type IntegrationId,
  } from "./integrations/integrationStatus";
  import type { SettingsCardStatus } from "./settingsCards";
  import {
    WifiHighIcon as WifiHigh,
    WifiSlashIcon as WifiSlash,
    DiscordLogoIcon as DiscordLogo,
  } from "phosphor-svelte";
  import { siFfmpeg } from "simple-icons";

  interface IntegrationCard {
    id: IntegrationId;
    title: string;
    blurb: string;
    status: SettingsCardStatus;
  }

  let openId = $state<IntegrationId | null>(null);

  const t = (key: string, params?: Record<string, string>) => i18n.t(key, params ?? {});
  const online = $derived(prefs.onlineEnabled);

  // Offline, the online cards keep their place but read "Offline" and cannot be opened.
  const onlineStatus = (status: SettingsCardStatus) => (online ? status : offlineStatus(t));

  const onlineCards = $derived<IntegrationCard[]>([
    {
      id: "listenbrainz",
      title: "ListenBrainz",
      blurb: t("settingsCards.blurbListenbrainz"),
      status: onlineStatus(listenbrainzStatus(t, scrobblerStore.username)),
    },
    {
      id: "lastfm",
      title: "Last.fm",
      blurb: t("settingsCards.blurbLastfm"),
      status: onlineStatus(
        lastfmStatus(t, {
          username: scrobblerStore.lastfmUsername,
          credentialsConfigured: scrobblerStore.lastfmCredentialsConfigured,
          pendingToken: scrobblerStore.lastfmPendingToken,
        }),
      ),
    },
    {
      id: "musicbrainz",
      title: "MusicBrainz",
      blurb: t("settingsCards.blurbMusicbrainz"),
      status: onlineStatus(musicbrainzStatus(t, musicbrainzStore)),
    },
    {
      id: "fanart",
      title: "fanart.tv",
      blurb: t("settingsCards.blurbFanart"),
      status: onlineStatus(fanartStatus(t, fanartKeyStore.status)),
    },
    {
      id: "discord",
      title: "Discord",
      blurb: t("settingsCards.blurbDiscord"),
      status: onlineStatus(
        discordStatus(t, {
          enabled: scrobblerStore.discordEnabled,
          status: scrobblerStore.discordStatus,
        }),
      ),
    },
  ]);

  const localCards = $derived<IntegrationCard[]>([
    {
      id: "picard",
      title: "MusicBrainz Picard",
      blurb: t("settingsCards.blurbPicard"),
      status: picardStatus(t, picardStore.available),
    },
    {
      id: "ffmpeg",
      title: "FFmpeg",
      blurb: t("settingsCards.blurbFfmpeg"),
      status: ffmpegStatus(t, ffmpegStore),
    },
  ]);

  const openCard = $derived(
    [...onlineCards, ...localCards].find((card) => card.id === openId) ?? null,
  );
  const openIsOnline = $derived(onlineCards.some((card) => card.id === openId));

  // The modal renders only while its card is enabled, so going offline with an online
  // integration open closes it, and coming back online does not reopen it.
  $effect(() => {
    if (openIsOnline && !online) openId = null;
  });

  onMount(() => {
    scrobblerStore.init();
    fanartKeyStore.refresh();
  });
</script>

{#snippet cardIcon(id: IntegrationId)}
  {#if id === "listenbrainz"}
    <img src="/listenbrainz-icon.png" alt="" class="w-6 h-6 object-contain" />
  {:else if id === "lastfm"}
    <img src="/lastfm-icon.svg" alt="" class="w-6 h-6 object-contain rounded" />
  {:else if id === "musicbrainz"}
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 25 28" class="w-5 h-5" aria-hidden="true">
      <polygon fill="#ba478f" points="12 0 0 7 0 21 12 28 12 0" />
      <polygon fill="#eb743b" points="13 0 25 7 25 21 13 28 13 0" />
    </svg>
  {:else if id === "fanart"}
    <img src="/fanart-icon.svg" alt="" class="w-6 h-6 object-contain" />
  {:else if id === "discord"}
    <DiscordLogo class="w-5 h-5 text-[#5865F2]" weight="fill" />
  {:else if id === "picard"}
    <img src="/picard-icon.png" alt="" class="w-6 h-6 object-contain" />
  {:else}
    <svg
      viewBox="0 0 24 24"
      class="w-5 h-5 text-brand-accent-text"
      fill="currentColor"
      aria-hidden="true"
    >
      <path d={siFfmpeg.path} />
    </svg>
  {/if}
{/snippet}

{#snippet cardGrid(cards: IntegrationCard[], enabled: boolean)}
  <div class="settings-card-grid">
    {#each cards as card (card.id)}
      <SettingsOverviewCard
        title={card.title}
        blurb={card.blurb}
        status={card.status}
        disabled={!enabled}
        onclick={() => (openId = card.id)}
      >
        {#snippet icon()}
          {@render cardIcon(card.id)}
        {/snippet}
      </SettingsOverviewCard>
    {/each}
  </div>
{/snippet}

<div class="space-y-8">
  <!-- Online services, with the Online / Offline master toggle (#1398) -->
  <section class="space-y-3">
    <div class="flex justify-between items-start gap-4">
      <div class="flex items-center gap-3 min-w-0">
        <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
          {#if online}
            <WifiHigh class="w-5 h-5" />
          {:else}
            <WifiSlash class="w-5 h-5" />
          {/if}
        </div>
        <div class="space-y-1 min-w-0">
          <h3 class="font-bold text-sm text-brand-text-primary">
            {i18n.t("settingsCards.onlineServicesTitle")}
          </h3>
          <p class="text-xs text-brand-text-secondary leading-relaxed">
            {i18n.t("settingsCards.onlineServicesHint")}
          </p>
        </div>
      </div>
      <Toggle
        checked={online}
        onchange={(v) => prefs.setOnlineEnabled(v)}
        label={i18n.t("settingsCards.onlineServicesTitle")}
        onText={i18n.t("settings.onlineLabel")}
        offText={i18n.t("settings.offlineLabel")}
      />
    </div>
    {@render cardGrid(onlineCards, online)}
  </section>

  <section class="space-y-3">
    <div class="space-y-1">
      <h3 class="font-bold text-sm text-brand-text-primary">
        {i18n.t("settingsCards.localToolsTitle")}
      </h3>
      <p class="text-xs text-brand-text-secondary leading-relaxed">
        {i18n.t("settingsCards.localToolsHint")}
      </p>
    </div>
    {@render cardGrid(localCards, true)}
  </section>
</div>

{#if openCard && (online || !openIsOnline)}
  <SettingsDetailModal
    title={openCard.title}
    status={openCard.status}
    onClose={() => (openId = null)}
  >
    {#snippet icon()}
      {@render cardIcon(openCard.id)}
    {/snippet}
    {#if openCard.id === "listenbrainz"}
      <ListenBrainzPanel />
    {:else if openCard.id === "lastfm"}
      <LastfmPanel />
    {:else if openCard.id === "musicbrainz"}
      <MusicBrainzPanel />
    {:else if openCard.id === "fanart"}
      <FanartPanel />
    {:else if openCard.id === "discord"}
      <DiscordPanel />
    {:else if openCard.id === "picard"}
      <PicardPanel />
    {:else}
      <FfmpegPanel />
    {/if}
  </SettingsDetailModal>
{/if}
