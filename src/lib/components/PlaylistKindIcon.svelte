<script lang="ts">
  import { getPlaylistCardTheme, type PlaylistCardThemeKind } from "../utils/playlistCardTheme";
  import { countryFlagUrl } from "../utils/countryFlags";

  interface Props {
    kind: PlaylistCardThemeKind;
    /** Size classes, e.g. "w-10 h-10". */
    sizeClass: string;
    /** ISO 3166-1 alpha-2 country code when `kind === "country"`. */
    countryCode?: string | null;
    /** `"tinted"` uses the kind's theme color; `"overlay"` renders a white drop-shadowed glyph for cover overlays. */
    variant?: "tinted" | "overlay";
    flagTestId?: string;
  }

  let { kind, sizeClass, countryCode = null, variant = "tinted", flagTestId }: Props = $props();

  const theme = $derived(getPlaylistCardTheme(kind));
  const Icon = $derived(theme.icon);
  const flagUrl = $derived(kind === "country" ? countryFlagUrl(countryCode) : null);
</script>

{#if variant === "tinted" && kind === "missing_musicbrainz"}
  <img src="/picard-icon.png" alt="Picard" class="{sizeClass} object-contain" />
{:else if flagUrl}
  <img
    src={flagUrl}
    alt=""
    class="{sizeClass} rounded-full {variant === 'overlay' ? 'drop-shadow-md' : 'object-contain'}"
    aria-hidden="true"
    data-testid={flagTestId}
  />
{:else if variant === "overlay"}
  <Icon class="{sizeClass} text-white drop-shadow-md" aria-hidden="true" />
{:else}
  <Icon class="{sizeClass} {theme.iconColorClass} {kind === 'favourites' ? 'fill-current' : ''}" />
{/if}
