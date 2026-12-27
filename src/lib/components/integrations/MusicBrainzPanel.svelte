<script lang="ts">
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
