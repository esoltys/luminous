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

/** The fill-mode options for `Tabs`, translated in the current locale. Call inside a reactive context so a locale change re-renders. */
export function populationModeOptions(): {
  value: QueuePopulationMode;
  label: string;
  title: string;
}[] {
  return POPULATION_MODES.map((m) => ({
    value: m.value,
    label: i18n.t(m.labelKey),
    title: i18n.t(m.tooltipKey),
  }));
}

/** Accessible name of the fill-mode tab row. */
export function populationModeAriaLabel(): string {
  return i18n.t("playlists.populationModeLabel");
}
