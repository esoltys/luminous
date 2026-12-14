<!--
  @component
  Settings → Integrations: an overview of every online service and local tool as a card with a
  one-line status. Clicking a card opens that integration's panel (`integrations/*Panel.svelte`)
  in a detail modal, so only one is open at a time. While offline the online cards stay visible
  but disabled. A last "Metadata" section holds the Blocked online metadata card, which opens its
  list dialog directly and works offline because it only lists local decisions.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../stores/i18n.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { ffmpegStore } from "../stores/ffmpeg.svelte";
  import { musicbrainzStore } from "../stores/musicbrainz.svelte";
  import { scrobblerStore } from "../stores/scrobbler.svelte";
  import { fanartKeyStore } from "../stores/fanartKey.svelte";
  import { onedriveStore } from "../stores/onedrive.svelte";
  import Toggle from "./Toggle.svelte";
  import BlockedMetadataModal from "./BlockedMetadataModal.svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import IntegrationLogo from "./integrations/IntegrationLogo.svelte";
  import ListenBrainzPanel from "./integrations/ListenBrainzPanel.svelte";
  import LastfmPanel from "./integrations/LastfmPanel.svelte";
  import MusicBrainzPanel from "./integrations/MusicBrainzPanel.svelte";
  import FanartPanel from "./integrations/FanartPanel.svelte";
  import DiscordPanel from "./integrations/DiscordPanel.svelte";
  import OneDrivePanel from "./integrations/OneDrivePanel.svelte";
  import PicardPanel from "./integrations/PicardPanel.svelte";
  import FfmpegPanel from "./integrations/FfmpegPanel.svelte";
  import {
    blockedMetadataStatus,
    discordStatus,
    fanartStatus,
    ffmpegStatus,
    lastfmStatus,
    listenbrainzStatus,
    musicbrainzStatus,
    offlineStatus,
    onedriveStatus,
    picardStatus,
    type IntegrationId,
  } from "./integrations/integrationStatus";
  import type { SettingsCardStatus } from "./settingsCards";
  import {
    ProhibitIcon as Prohibit,
    WifiHighIcon as WifiHigh,
    WifiSlashIcon as WifiSlash,
  } from "phosphor-svelte";

  interface IntegrationCard {
    id: IntegrationId;
    title: string;
    blurb: string;
    status: SettingsCardStatus;
    /** Short tag on the card and beside the dialog title, e.g. "Preview". */
    badge?: string;
    /** Needs the network: disabled, and closed if open, while the app is offline. */
    online: boolean;
  }

  let openId = $state<IntegrationId | null>(null);

  const t = (key: string, params?: Record<string, string>) => i18n.t(key, params ?? {});
  const online = $derived(prefs.onlineEnabled);

  // Offline, the online cards keep their place but read "Offline" and cannot be opened.
  const onlineStatus = (status: SettingsCardStatus) => (online ? status : offlineStatus(t));

  const onlineCards = $derived<IntegrationCard[]>([
    {
      id: "listenbrainz",
      online: true,
      title: "ListenBrainz",
      blurb: t("settingsCards.blurbListenbrainz"),
      status: onlineStatus(listenbrainzStatus(t, scrobblerStore.username)),
    },
    {
      id: "lastfm",
      online: true,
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
      online: true,
      title: "MusicBrainz",
      blurb: t("settingsCards.blurbMusicbrainz"),
      status: onlineStatus(musicbrainzStatus(t, musicbrainzStore)),
    },
    {
      id: "fanart",
      online: true,
      title: "fanart.tv",
      blurb: t("settingsCards.blurbFanart"),
      status: onlineStatus(fanartStatus(t, fanartKeyStore.status)),
    },
    {
      id: "discord",
      online: true,
      title: "Discord",
      blurb: t("settingsCards.blurbDiscord"),
      status: onlineStatus(
        discordStatus(t, {
          enabled: scrobblerStore.discordEnabled,
          status: scrobblerStore.discordStatus,
        }),
      ),
    },
    {
      id: "onedrive",
      online: true,
      title: "Microsoft OneDrive",
      blurb: t("settingsCards.blurbOnedrive"),
      badge: t("settingsCards.previewBadge"),
      status: onlineStatus(onedriveStatus(t, onedriveStore)),
    },
  ]);

  const localCards = $derived<IntegrationCard[]>([
    {
      id: "picard",
      online: false,
      title: "MusicBrainz Picard",
      blurb: t("settingsCards.blurbPicard"),
      status: picardStatus(t, picardStore.available),
    },
    {
      id: "ffmpeg",
      online: false,
      title: "FFmpeg",
      blurb: t("settingsCards.blurbFfmpeg"),
      status: ffmpegStatus(t, ffmpegStore),
    },
  ]);

  // The modal renders only while its card is enabled, so going offline with an online
  // integration open closes it; the effect forgets it so coming back online does not reopen it.
  const openCard = $derived(
    [...onlineCards, ...localCards].find(
      (card) => card.id === openId && (online || !card.online),
    ) ?? null,
  );
  $effect(() => {
    if (openId && !openCard) openId = null;
  });
  $effect(() => {
    if (onedriveStore.panelOpenRequested && online) {
      openId = "onedrive";
      onedriveStore.panelOpenRequested = false;
    }
  });

  // Blocked online metadata: the card shows the backend's count, read on mount and again whenever
  // the list dialog closes, so an unblock is reflected from what the backend holds rather than
  // assumed. `null` until the first read settles, so the card does not flash "None blocked" while
  // loading. A failed read is logged and shown as empty; the dialog reports its own load error.
  let blockedCount = $state<number | null>(null);
  let showBlockedMetadata = $state(false);

  async function refreshBlockedCount() {
    try {
      const rejections = await invoke<unknown[] | null>("list_metadata_rejections");
      blockedCount = rejections?.length ?? 0;
    } catch (e) {
      console.error("Failed to count blocked metadata:", e);
      blockedCount ??= 0;
    }
  }

  const plural = (key: string, count: number) => i18n.plural(key, count);

  onMount(() => {
    scrobblerStore.init();
    fanartKeyStore.refresh();
    onedriveStore.init();
    refreshBlockedCount();
  });
</script>

{#snippet cardGrid(cards: IntegrationCard[], enabled: boolean)}
  <div class="settings-card-grid">
    {#each cards as card (card.id)}
      <SettingsOverviewCard
        title={card.title}
        blurb={card.blurb}
        status={card.status}
        badge={card.badge}
        disabled={!enabled}
        onclick={() => (openId = card.id)}
      >
        {#snippet icon()}
          <IntegrationLogo id={card.id} />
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

  <section class="space-y-3">
    <div class="space-y-1">
      <h3 class="font-bold text-sm text-brand-text-primary">
        {i18n.t("settingsCards.metadataTitle")}
      </h3>
      <p class="text-xs text-brand-text-secondary leading-relaxed">
        {i18n.t("settingsCards.metadataHint")}
      </p>
    </div>
    <div class="settings-card-grid">
      {#if blockedCount !== null}
        <SettingsOverviewCard
          title={i18n.t("settings.blockedMetadataTitle")}
          blurb={i18n.t("settingsCards.blurbBlockedMetadata")}
          status={blockedMetadataStatus(t, plural, blockedCount)}
          onclick={() => (showBlockedMetadata = true)}
        >
          {#snippet icon()}
            <Prohibit class="w-5 h-5 text-brand-accent-text" />
          {/snippet}
        </SettingsOverviewCard>
      {/if}
    </div>
  </section>
</div>

{#if showBlockedMetadata}
  <BlockedMetadataModal
    onClose={() => {
      showBlockedMetadata = false;
      refreshBlockedCount();
    }}
  />
{/if}

{#if openCard}
  <SettingsDetailModal
    title={openCard.title}
    badge={openCard.badge}
    status={openCard.status}
    onClose={() => (openId = null)}
  >
    {#snippet icon()}
      <IntegrationLogo id={openCard.id} />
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
    {:else if openCard.id === "onedrive"}
      <OneDrivePanel />
    {:else if openCard.id === "picard"}
      <PicardPanel />
    {:else}
      <FfmpegPanel />
    {/if}
  </SettingsDetailModal>
{/if}
