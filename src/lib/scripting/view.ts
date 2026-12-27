import { smartBuilderStore } from "../stores/smartBuilder.svelte";
import { prefs } from "../stores/prefs.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { organizeStore } from "../stores/organizer.svelte";
import type { ScriptViewApi, ScriptViewMode, ScriptViewSurface, ScriptWaitApi } from "./types";

const VIEW_MODE_SETTERS: Record<ScriptViewSurface, (mode: ScriptViewMode) => void> = {
  albums: (m) => prefs.setAlbumsViewMode(m),
  artists: (m) => prefs.setArtistsViewMode(m),
  playlistsAuto: (m) => prefs.setPlaylistsAutoViewMode(m),
  playlistsCustom: (m) => prefs.setPlaylistsCustomViewMode(m),
  genres: (m) => prefs.setGenreCardsViewMode(m),
  pinned: (m) => prefs.setPinnedViewMode(m),
  artistReleases: (m) => prefs.setArtistReleasesViewMode(m),
  artistPlaylists: (m) => prefs.setArtistPlaylistsViewMode(m),
};

/**
 * Creates the view-preferences controller: store-level settings that are
 * otherwise reached by clicking through menus.
 */
export function createViewController(wait: ScriptWaitApi): ScriptViewApi {
  return {
    async setViewModes(modes) {
      for (const [surface, mode] of Object.entries(modes) as Array<
        [ScriptViewSurface, ScriptViewMode]
      >) {
        VIEW_MODE_SETTERS[surface](mode);
      }
      await wait.settled();
    },

    async setSeekbarMode(mode) {
      if (prefs.seekBarMode !== mode) prefs.setSeekBarMode(mode);
      await wait.settled();
    },

    async setColumnVisible(column, visible) {
      // Remote callers pass plain strings, so the key is checked at run time as well.
      const key = column;
      if (!(key in collectionStore.visibleColumns)) {
        throw new Error(
          `Unknown song-table column "${column}". Valid: ${Object.keys(collectionStore.visibleColumns).join(", ")}`,
        );
      }
      if (collectionStore.visibleColumns[key] !== visible) collectionStore.toggleColumn(key);
      await wait.settled();
    },

    async setOrganizeTemplate(template) {
      await organizeStore.updateConfig({ preset: "custom", template });
      await wait.settled();
    },

    async openSmartPlaylistBuilder(rules) {
      smartBuilderStore.open(rules);
      await wait.settled();
    },
  };
}
