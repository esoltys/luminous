import type { Messages } from "./index";

/** American spelling (color, favorite, canceled) over the Canadian English base. Sparse: only the strings that differ; everything else falls back to `en-CA`. */
export const enUS: Messages = {
  home: {
    rewindSubtitle: "Favorites from this year you haven't played lately",
  },
  settings: {
    ratingStyleHeart: "Heart (favorite)",
    ratingStyleHint:
      "Choose Heart to mark songs as favorites, 5-star for half-step ratings, or Both to display hearts and star ratings side-by-side. Album ratings always use 5 stars.",
    folderColor: "Badge Color",
    themesSubtitle: "Customize the visual appearance and colors of Luminous.",
    importColors: "Reset Colors",
    accentLabel: "Accent Color",
    accentHoverLabel: "Accent Hover Color",
    bordersLabel: "Border Color",
    colorPalette: "Color Palette",
    textColors: "Text Colors",
    addonBundleHolidayDescription: "Four festive overlays that adapt to your active color theme.",
    addonUsesYourColors: "Uses your theme colors",
    addonDescriptionMothman:
      "A tiny cryptid dances along the top of the player bar. Updated to adapt to your color theme.",
  },
  playlists: {
    autoFavourites: "Favorite Songs",
    populationModeFavourites: "Favorites",
    populationModeTooltipFamiliar: "Favor your most-played songs",
    populationModeEmptyFavourites:
      "No Favorite tracks found in this category. Heart some songs or switch fill mode.",
  },
  artistEvents: {
    cancelled: "Canceled",
  },
  rating: {
    favoriteTooltip: "Add to favorites",
    unfavoriteTooltip: "Remove from favorites",
  },
  listenbrainz: {
    ratingsHint: "Submit favorite tracks as loved tracks",
  },
  lastfm: {
    lovedTracksHint: "Sync favorite songs with Last.fm loved tracks",
  },
  curation: {
    favouriteLabel: "Favorite",
    reassuranceLoved: "Favorite heart will carry over",
  },
};
