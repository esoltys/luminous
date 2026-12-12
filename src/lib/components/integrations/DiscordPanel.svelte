<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { scrobblerStore } from "../../stores/scrobbler.svelte";
  import Button from "../Button.svelte";
  import Toggle from "../Toggle.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";
  import { WarningIcon as AlertTriangle } from "phosphor-svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import { DiscordLogoIcon as DiscordLogo } from "phosphor-svelte";
</script>

<div class="space-y-5">
  <div class="flex justify-between items-center gap-4">
    <div class="flex items-center gap-3 min-w-0">
      <div
        class="w-9 h-9 rounded-lg bg-[#5865F2]/15 flex items-center justify-center text-[#5865F2] shrink-0"
      >
        <DiscordLogo class="w-5 h-5" weight="fill" />
      </div>
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("discord.integrationTitle")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          <span class="text-brand-text-primary font-medium">Discord Rich Presence</span>
          {" "}{i18n.t("discord.integrationDesc")}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-3 shrink-0">
      {#if scrobblerStore.discordEnabled}
        {#if scrobblerStore.discordStatus === "connected"}
          <span
            class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium shrink-0"
          >
            <Check class="w-3 h-3" />
            {i18n.t("discord.statusConnected")}
          </span>
        {:else if scrobblerStore.discordStatus === "not_running"}
          <span
            class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-text-primary/10 text-brand-text-primary border border-brand-border font-medium shrink-0"
          >
            <AlertTriangle class="w-3 h-3" />
            {i18n.t("discord.statusNotRunning")}
          </span>
        {:else}
          <span
            class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full chip-neutral font-medium shrink-0"
          >
            {i18n.t("discord.statusDisconnected")}
          </span>
        {/if}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => scrobblerStore.checkDiscordStatus()}
          disabled={scrobblerStore.isCheckingDiscord}
          class="text-xs text-brand-text-secondary hover:text-brand-text-primary shrink-0"
          title={i18n.t("discord.recheckTooltip")}
          aria-label={i18n.t("discord.recheckTooltip", {}, "Check Discord connection status")}
        >
          <RefreshCw class="w-3.5 h-3.5 {scrobblerStore.isCheckingDiscord ? 'animate-spin' : ''}" />
        </Button>
      {/if}
    </div>
  </div>

  <div class="flex items-center justify-between gap-4 py-1 pt-2 border-t border-brand-border/60">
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
    <div class="ms-2 ps-3 border-s-2 border-brand-accent/30 flex flex-col gap-3 py-1">
      <div class="flex items-center justify-between gap-4 py-1">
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

      <div class="flex items-center justify-between gap-4 py-1">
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
</div>
