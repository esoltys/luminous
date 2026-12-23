<script lang="ts">
  import {
    PlayIcon as Play,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    PencilSimpleIcon as Pencil,
    TrashIcon as Trash2,
  } from "phosphor-svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { showError } from "../../utils/actionError";
  import { playlistsStore } from "../../stores/playlists.svelte";
  import { radioStore } from "../../stores/radio.svelte";
  import { toastStore } from "../../stores/toast.svelte";
  import { isStationList } from "../../utils/playlist";
  import type { RadioDirectoryStation, Song } from "../../types";
  import AddToPlaylistSubmenu from "../AddToPlaylistSubmenu.svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";
  import ContextMenuDivider from "../ContextMenuDivider.svelte";
  import CoverArtMenuItems from "../CoverArtMenuItems.svelte";

  interface Props {
    x: number;
    y: number;
    station: RadioDirectoryStation;
    onClose: () => void;
    /** Optional playback override (e.g. playing within a Radio Playlist). */
    onPlay?: () => void;
    /** Optional remove callback shown when viewing a manual Radio Playlist. */
    onRemove?: () => void;
  }

  let { x, y, station, onClose, onPlay, onRemove }: Props = $props();

  const saved = $derived(radioStore.isSaved(station.stationuuid));
  const manualStationLists = $derived(
    playlistsStore.playlists.filter((p) => isStationList(p) && !p.dynamic_enabled),
  );

  async function addToStationPlaylist(playlistId: number, playlistName: string) {
    try {
      const song = await invoke<Song>("materialize_radio_station", {
        stationuuid: station.stationuuid,
      });
      await playlistsStore.addSongsToPlaylist(playlistId, [song.id]);
      toastStore.show(
        i18n.t("playlists.addedToPlaylistSuccess", { name: playlistName }),
        "success",
      );
    } catch (err) {
      showError(i18n.t("actionErrors.addToPlaylist", { name: playlistName }), err);
    }
  }

  async function createAndAddToStationPlaylist(name: string) {
    try {
      const pl = await radioStore.createManualStationList(name);
      await addToStationPlaylist(pl.id, pl.name);
    } catch (err) {
      showError(i18n.t("actionErrors.createPlaylist", { name }), err);
    }
  }

  onMount(() => {
    void radioStore.ensureSavedLoaded();
  });
</script>

<ContextMenu {x} {y} {onClose}>
  <div
    class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
  >
    {station.name || i18n.t("radio.unnamedStation")}
  </div>

  {#if station.playable}
    <ContextMenuItem
      icon={Play}
      accent
      label={i18n.t("radio.playStationMenu")}
      onclick={() => {
        if (onPlay) {
          onPlay();
        } else {
          void radioStore.playStation(station);
        }
        onClose();
      }}
    />
    <ContextMenuDivider />
  {/if}

  <ContextMenuItem
    icon={saved ? PinOff : Pin}
    label={saved ? i18n.t("radio.unsaveStation") : i18n.t("radio.saveStation")}
    onclick={() => {
      void radioStore.toggleSaveByUuid(station.stationuuid);
      onClose();
    }}
  />
  <ContextMenuItem
    icon={Pencil}
    label={i18n.t("radio.editStationMenu")}
    onclick={() => {
      radioStore.openStationEditor(station);
      onClose();
    }}
  />
  <ContextMenuDivider />
  <AddToPlaylistSubmenu
    playlists={manualStationLists}
    showActive={false}
    label={i18n.t("radio.addToStationList")}
    emptyLabel={i18n.t("radio.noManualStationLists")}
    newPlaylistLabel={i18n.t("radio.newRadioPlaylistEllipsis")}
    defaultNewName={i18n.t("radio.untitledStationListName")}
    onSelectPlaylist={(pl) => addToStationPlaylist(pl.id, pl.name)}
    onCreatePlaylist={(name) => createAndAddToStationPlaylist(name)}
    {onClose}
  />
  {#if onRemove}
    <ContextMenuDivider />
    <ContextMenuItem
      icon={Trash2}
      label={i18n.t("playlists.removeFromPlaylist")}
      onclick={() => {
        onRemove();
        onClose();
      }}
    />
  {/if}
  <ContextMenuDivider />
  <CoverArtMenuItems target={{ kind: "radio_station", uuid: station.stationuuid }} {onClose} />
</ContextMenu>
