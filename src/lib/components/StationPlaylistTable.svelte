<script lang="ts">
  import { playlistsStore } from "../stores/playlists.svelte";
  import { playerStore } from "../stores/player.svelte";
  import type { Playlist, PlaylistItem, RadioDirectoryStation } from "../types";
  import { isPlaylistItemUnavailable, unavailablePlaylistItemReason } from "../utils/playlist";
  import { radioStore, stationUuidFromPath } from "../stores/radio.svelte";
  import RadioStationContextMenu from "./radio/RadioStationContextMenu.svelte";
  import RadioTable, { type RadioTableRow } from "./radio/RadioTable.svelte";
  import { compareRadioRows, stationForPlaylistItem } from "../utils/radioColumns";
  import type { Snippet } from "svelte";

  interface Props {
    playlist: Playlist;
    /** The playlist's items after search, in playlist order. */
    items: PlaylistItem[];
    reorderable: boolean;
    selectedKeys?: Set<string>;
    emptyState: Snippet;
    onPlayRow: (uuid: string) => void;
    onRemove: (uuid: string) => void;
    onReorder: (fromIndex: number, toIndex: number, selectedKeys: string[]) => void;
  }

  let {
    playlist,
    items,
    reorderable,
    selectedKeys = $bindable(new Set()),
    emptyState,
    onPlayRow,
    onRemove,
    onReorder,
  }: Props = $props();

  let stationContextMenu = $state<{ x: number; y: number; row: RadioTableRow } | null>(null);
  /** Directory details by uuid; `null` once the directory turned out not to have one. */
  let stationMetaByUuid = $state<Map<string, RadioDirectoryStation | null>>(new Map());
  let stationSortField = $state<string>("position");
  let stationSortAsc = $state(true);
  let indexByUuid = $derived(
    new Map(playlistsStore.activePlaylistTracks.map((t, i) => [t.uuid, i])),
  );

  $effect(() => {
    const uuids = playlistsStore.activePlaylistTracks
      .map((t) => stationUuidFromPath(t.song?.path)?.toLowerCase())
      .filter((u): u is string => !!u && !stationMetaByUuid.has(u));
    if (uuids.length === 0) return;
    let cancelled = false;
    void radioStore.getStationsByUuids(uuids).then((stations) => {
      if (cancelled) return;
      const next = new Map(stationMetaByUuid);
      for (const uuid of uuids) next.set(uuid, null);
      for (const s of stations) next.set(s.stationuuid.toLowerCase(), s);
      stationMetaByUuid = next;
    });
    return () => {
      cancelled = true;
    };
  });

  function toggleStationSort(field: string) {
    if (stationSortField === field) {
      stationSortAsc = !stationSortAsc;
    } else {
      stationSortField = field;
      stationSortAsc = field === "name" || field === "country" || field === "position";
    }
  }

  function itemToRadioRow(item: PlaylistItem): RadioTableRow {
    const song = item.song;
    const uuid = stationUuidFromPath(song?.path)?.toLowerCase() ?? "";
    const missing = isPlaylistItemUnavailable(item);
    const station = stationForPlaylistItem(
      item,
      uuid,
      uuid ? (stationMetaByUuid.get(uuid) ?? undefined) : undefined,
      missing,
    );
    return {
      key: item.uuid,
      station,
      song,
      disabled: missing,
      disabledTooltip: missing ? unavailablePlaylistItemReason(item) : undefined,
      underlyingIndex: indexByUuid.get(item.uuid) ?? -1,
    };
  }

  let radioRangeSelectionRows = $derived(playlistsStore.activePlaylistTracks.map(itemToRadioRow));

  let radioTableRows = $derived.by(() => {
    const base = items.map(itemToRadioRow);
    if (stationSortField === "position") {
      return stationSortAsc ? base : [...base].reverse();
    }
    return [...base].sort((a, b) => compareRadioRows(a, b, stationSortField, stationSortAsc));
  });

  /** The rows as displayed, for playing them in that order. */
  export function rows(): RadioTableRow[] {
    return radioTableRows;
  }
</script>

<RadioTable
  rows={radioTableRows}
  rangeSelectionOrder={radioRangeSelectionRows}
  mode="playlist"
  leadingColumnWidth="48px"
  sortField={stationSortField}
  sortAsc={stationSortAsc}
  onToggleSort={toggleStationSort}
  positionSortField="position"
  bind:selectedKeys
  {emptyState}
  onRowDoubleClick={(row) => onPlayRow(row.key)}
  onRowContextMenu={(e, row) => {
    stationContextMenu = { x: e.clientX, y: e.clientY, row };
  }}
  onRemoveFromPlaylist={(row) => onRemove(row.key)}
  onReorder={reorderable ? onReorder : undefined}
  isRowPlaying={(row) =>
    (!!playerStore.playlistItemUuid && playerStore.playlistItemUuid === row.key) ||
    (!!playerStore.currentSong && !!row.song && playerStore.currentSong.id === row.song.id)}
  interactiveWhenDisabled
/>

{#if stationContextMenu}
  {const row = $derived(stationContextMenu.row)}
  <RadioStationContextMenu
    x={stationContextMenu.x}
    y={stationContextMenu.y}
    station={row.station}
    onPlay={() => onPlayRow(row.key)}
    onRemove={playlist.dynamic_enabled ? undefined : () => onRemove(row.key)}
    onClose={() => {
      stationContextMenu = null;
    }}
  />
{/if}
