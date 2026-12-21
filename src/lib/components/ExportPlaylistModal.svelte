<!--
  @component
  Modal for choosing relative vs. absolute paths and exporting a playlist file via the
  native save dialog. Shared by `PlaylistView.svelte` and `PlaylistCardContextMenu.svelte`.
-->
<script lang="ts">
  import { ExportIcon as FileOutput } from "phosphor-svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { i18n } from "../stores/i18n.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import type { Playlist } from "../types";
  import { portal } from "../utils/portal";
  import Button from "./Button.svelte";
  import RadioGroup from "./RadioGroup.svelte";

  interface Props {
    playlist: Playlist;
    onClose: () => void;
  }

  let { playlist, onClose }: Props = $props();

  let exportRelative = $state(true);

  async function triggerExport() {
    try {
      const savePath = await save({
        title: i18n.t("playlists.exportPlaylistTooltip"),
        defaultPath: `${playlist.name}.m3u8`,
        filters: [
          { name: "M3U8 Playlist (*.m3u8)", extensions: ["m3u8"] },
          { name: "M3U Playlist (*.m3u)", extensions: ["m3u"] },
          { name: "PLS Playlist (*.pls)", extensions: ["pls"] },
          { name: "XSPF Playlist (*.xspf)", extensions: ["xspf"] },
        ],
      });
      if (savePath && typeof savePath === "string") {
        await playlistsStore.exportPlaylist(playlist.id, savePath, exportRelative);
        onClose();
      }
    } catch (err) {
      console.error("Failed to export playlist:", err);
    }
  }
</script>

<div
  {@attach portal}
  class="fixed inset-0 z-50 flex items-center justify-center modal-scrim select-none"
>
  <div class="bg-brand-sidebar border border-brand-border rounded-xl p-5 w-96 shadow-2xl space-y-4">
    <h3 class="text-base font-bold text-brand-text-primary flex items-center gap-2">
      <FileOutput class="w-5 h-5 text-brand-accent-text" />
      {i18n.t("playlists.exportModalTitle")}
    </h3>
    <RadioGroup
      name="exportPathType"
      bind:value={exportRelative}
      ariaLabel={i18n.t("playlists.exportModalTitle")}
      options={[
        { value: true, label: i18n.t("playlists.useRelativePaths") },
        { value: false, label: i18n.t("playlists.useAbsolutePaths") },
      ]}
    />
    <div class="flex justify-end gap-3 pt-2">
      <Button onclick={onClose} variant="secondary" size="sm">
        {i18n.t("playlists.cancelBtn")}
      </Button>
      <Button onclick={triggerExport} variant="primary" size="sm">
        {i18n.t("playlists.exportBtn")}
      </Button>
    </div>
  </div>
</div>
