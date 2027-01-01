<script lang="ts">
  import { ArrowUpRightIcon as ArrowUpRight } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import LinkButton from "../LinkButton.svelte";
</script>

<p class="text-xs text-brand-text-secondary leading-relaxed">
  <LinkButton tone="accent" inline onclick={() => openExternalUrl("https://musicbrainz.org")}>
    MusicBrainz
  </LinkButton>
  {i18n.t("musicbrainz.integrationDesc")}
</p>

<LinkButton
  tone="accent"
  iconPosition="end"
  onclick={() => openExternalUrl("https://metabrainz.org/donate")}
  class="text-xs"
>
  {#snippet icon()}
    <ArrowUpRight class="w-3 h-3" />
  {/snippet}
  {i18n.t("musicbrainz.donateLink")}
</LinkButton>
