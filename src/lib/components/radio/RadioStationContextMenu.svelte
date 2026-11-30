<script lang="ts">
  import {
    PlayIcon as Play,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    PencilSimpleIcon as Pencil,
    PlaylistIcon as ListMusic,
  } from "phosphor-svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { playlistsStore } from "../../stores/playlists.svelte";
  import { radioStore } from "../../stores/radio.svelte";
  import { toastStore } from "../../stores/toast.svelte";
  import { isStationList } from "../../utils/playlist";
  import type { RadioDirectoryStation, Song } from "../../types";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";
  import ContextMenuDivider from "../ContextMenuDivider.svelte";

  interface Props {
    x: number;
    y: number;
    station: RadioDirectoryStation;
    onClose: () => void;
  }

  let { x, y, station, onClose }: Props = $props();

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
      toastStore.show(err instanceof Error ? err.message : String(err), "error");
    }
    onClose();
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
        void radioStore.playStation(station);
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
  {#if manualStationLists.length > 0}
    <ContextMenuDivider />
    <div class="px-3 py-1 text-[10px] font-semibold text-brand-text-secondary">
      {i18n.t("radio.addToStationList")}
    </div>
    {#each manualStationLists as pl (pl.id)}
      <ContextMenuItem
        icon={ListMusic}
        label={pl.name}
        onclick={() => void addToStationPlaylist(pl.id, pl.name)}
      />
    {/each}
  {/if}
</ContextMenu>
