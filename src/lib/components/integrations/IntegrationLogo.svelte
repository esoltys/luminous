<!--
  @component
  The glyph for one integration, sized to sit inside the 40px tile of a `SettingsOverviewCard` and
  the 32px tile of its `SettingsDetailModal`. Decorative: the card and modal name the integration.
-->
<script lang="ts">
  import { DiscordLogoIcon as DiscordLogo } from "phosphor-svelte";
  import { siFfmpeg } from "simple-icons";
  import type { IntegrationId } from "./integrationStatus";

  let { id }: { id: IntegrationId } = $props();
</script>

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
{:else if id === "onedrive"}
  <svg viewBox="0 0 24 24" class="w-6 h-6" aria-hidden="true">
    <path
      fill="#0364B8"
      d="M14.5 9.5a5.5 5.5 0 0 0-10.35-1.15A4.25 4.25 0 0 0 5.25 16.5h4.3l4.95-7z"
    />
    <path
      fill="#0078D4"
      d="M14.5 9.5a5.5 5.5 0 0 0-5.16-3.6c-1.8 0-3.4.87-4.4 2.2l4.61 3.7 4.95-2.3z"
    />
    <path
      fill="#1490DF"
      d="M9.55 16.5h9.2a3.75 3.75 0 0 0 .5-7.46 5.5 5.5 0 0 0-4.75.46l-4.95 7z"
    />
    <path
      fill="#28A8EA"
      d="M19.25 9.04a3.75 3.75 0 0 0-3.43 2.23l-6.27 5.23h9.2a3.75 3.75 0 0 0 .5-7.46z"
    />
  </svg>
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
