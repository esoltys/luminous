import type { Messages } from "./index";

/** American spelling (color, favorite, canceled) over the Canadian English base. Sparse: only the strings that differ; everything else falls back to `en-CA`. */
export const enUS: Messages = {
  errors: {
    oneDriveCancelled: "The Microsoft sign-in or permission request was canceled.",
  },
  home: {
    rewindSubtitle: "Favorites from this year you haven't played lately",
  },
  shortcuts: {
    toggleFavourite: "Add or remove favorite",
  },
  settings: {
    luminousFootnote: "Colors shift to match whatever album art is playing now",
    luminousIdleFootnote:
      "Nothing playing, so these are the default colors. Play a song to match its album art.",
    luminousNoArtFootnote: "No album art to take colors from, so these are the default colors",
    ratingStyleHeart: "Heart (favorite)",
    ratingStyleHint:
      "Choose heart to mark songs as favorites, 5-star for half-step ratings, or both to display hearts and star ratings side-by-side. Album ratings always use 5 stars.",
    folderColor: "Badge color",
    themesSubtitle: "Customize the visual appearance and colors of Luminous.",
    importColors: "Reset colors",
    accentLabel: "Accent color",
    accentHoverLabel: "Accent hover color",
    bordersLabel: "Border color",
    colorPalette: "Color palette",
    textColors: "Text colors",
    addonBundleHolidayDescription: "Four festive overlays that adapt to your active color theme.",
    addonDescriptionMothman:
      "A tiny cryptid dances along the top of the player bar. Updated to adapt to your color theme.",
  },
  playlists: {
    autoFavourites: "Favorite Songs",
    populationModeFavourites: "Favorites",
    populationModeTooltipFamiliar: "Favor your most-played songs",
    populationModeEmptyFavourites:
      "No favorite tracks found in this category. Heart some songs or switch fill mode.",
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
  settingsCards: {
    blurbListenbrainz:
      "Save your listening history, get music recommendations, and sync favorites.",
  },
  songTags: {
    changeColorTooltip: "Change color",
  },
};
