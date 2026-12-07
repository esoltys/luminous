import { i18n } from "./stores/i18n.svelte";
import type { QueuePopulationMode } from "./types";

// Tab order per #120 feedback: All, Favourites, Familiar, Discover, Deep Cuts.
const POPULATION_MODES: {
  value: QueuePopulationMode;
  labelKey: string;
  tooltipKey: string;
}[] = [
  {
    value: "all",
    labelKey: "playlists.populationModeAll",
    tooltipKey: "playlists.populationModeTooltipAll",
  },
  {
    value: "favourites",
    labelKey: "playlists.populationModeFavourites",
    tooltipKey: "playlists.populationModeTooltipFavourites",
  },
  {
    value: "familiar",
    labelKey: "playlists.populationModeFamiliar",
    tooltipKey: "playlists.populationModeTooltipFamiliar",
  },
  {
    value: "discover",
    labelKey: "playlists.populationModeDiscover",
    tooltipKey: "playlists.populationModeTooltipDiscover",
  },
  {
    value: "deep_cuts",
    labelKey: "playlists.populationModeDeepCuts",
    tooltipKey: "playlists.populationModeTooltipDeepCuts",
  },
];

/**
 * The `options` and `ariaLabel` props of `Tabs` for the fill-mode switcher, translated in the current locale. Spread it into `<Tabs>`, inside a reactive context so a locale change re-renders.
 */
export function populationModeTabProps(): {
  options: { value: QueuePopulationMode; label: string; title: string }[];
  ariaLabel: string;
} {
  return {
    options: POPULATION_MODES.map((m) => ({
      value: m.value,
      label: i18n.t(m.labelKey),
      title: i18n.t(m.tooltipKey),
    })),
    ariaLabel: i18n.t("playlists.populationModeLabel"),
  };
}
