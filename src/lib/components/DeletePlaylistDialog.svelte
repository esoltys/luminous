<script lang="ts">
  import { displayPath } from "../stores/displayPath.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import type { Playlist } from "../types";
  import ConfirmDialog from "./ConfirmDialog.svelte";

  interface Props {
    playlist: Playlist;
    onConfirm: () => void;
    onCancel: () => void;
  }

  let { playlist, onConfirm, onCancel }: Props = $props();
</script>

<ConfirmDialog
  title={i18n.t("playlists.confirmDeletePlaylistTitle")}
  message={playlist.source_path
    ? i18n.t("playlists.confirmDeleteFilePlaylist", {
        name: playlist.name,
        path: displayPath(playlist.source_path),
      })
    : i18n.t("playlists.confirmDeletePlaylist", { name: playlist.name })}
  confirmLabel={i18n.t("playlists.deletePlaylistBtn")}
  cancelLabel={i18n.t("playlists.cancel")}
  {onConfirm}
  {onCancel}
/>
