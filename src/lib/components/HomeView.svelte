<script lang="ts">
  import { sameAlbum } from "$lib/utils/albumKey";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { navigationStore } from "../stores/navigation.svelte";
  import {
    ListPlusIcon as ListPlus,
    PlayIcon as Play,
    ShuffleIcon as Shuffle,
  } from "phosphor-svelte";
  import type {
    DailyMixSummary,
    HomeItem,
    Playlist,
    Song,
    StatsTopItem,
    TopAlbumItem,
    ScanProgress,
  } from "../types";
  import type { AlbumStatsPayload } from "../utils/stats";
  import { playerStore } from "../stores/player.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import HomeRowList from "./HomeRowList.svelte";
  import TopTenList from "./TopTenList.svelte";
  import PinnedRow from "./PinnedRow.svelte";
  import CardSection from "./CardSection.svelte";
  import PlaylistCardShell from "./PlaylistCardShell.svelte";
  import PlaylistCoverFrame from "./PlaylistCoverFrame.svelte";
  import CoverStack from "./CoverStack.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import DailyMixDetailView from "./DailyMixDetailView.svelte";
  import { songsToCoverStack } from "../utils/covers";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import LibraryWelcome from "./LibraryWelcome.svelte";
  import LibraryFolderSuggestions from "./LibraryFolderSuggestions.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { rememberScroll } from "../utils/scrollMemory";
  import { getDaypartBucket } from "../utils/daypart";
  import { formatWeekRange } from "../utils/date";
  import { provideCardAppearance } from "../utils/cardAppearance";

  // Home drops the filled, bordered box from every tile and list row beneath it (#2044).
  provideCardAppearance("plain");

  let topAlbums = $state<StatsTopItem[]>([]);
  let topAlbumsPeriodStart = $state<number | null>(null);
  let recentlyAdded = $state<HomeItem[]>([]);
  let featuredAlbums = $state<HomeItem[]>([]);
  let dailyMixes = $state<DailyMixSummary[]>([]);
  let dailyMixMenu = $state<{ x: number; y: number; mix: DailyMixSummary } | null>(null);
  let isLoading = $state(true);
  let libraryChangedDebounce: ReturnType<typeof setTimeout> | undefined;

  let showEmptyWelcome = $derived(
    !isLoading && topAlbums.length === 0 && recentlyAdded.length === 0,
  );

  /** Polled rather than computed once, so the greeting (and the Daypart Mix
   * pin's implicit "current bucket") actually flips while the user sits on
   * Home across a boundary, instead of only updating on the next unrelated
   * re-render (#223). Matches playlists.svelte.ts's own boundary-check
   * cadence. */
  let daypartBucket = $state(getDaypartBucket());
  let daypartPollTimer: ReturnType<typeof setInterval> | undefined;

  const topAlbumsRange = $derived(
    topAlbumsPeriodStart === null
      ? undefined
      : formatWeekRange(topAlbumsPeriodStart, i18n.currentLocale),
  );

  const timeOfDayGreeting = $derived.by((): string => {
    switch (daypartBucket) {
      case "morning":
        return i18n.t("home.greetingMorning");
      case "afternoon":
        return i18n.t("home.greetingAfternoon");
      case "evening":
        return i18n.t("home.greetingEvening");
      case "latenight":
        return i18n.t("home.greetingNight");
    }
  });

  /** Maps the weekly chart's `TopAlbumItem` (rank + movement, #662) onto the
   * generic `StatsTopItem` shape `TopTenList` renders, carrying the movement
   * fields through as extras so the rank column can show a trend icon. */
  function toStatsTopItem(item: TopAlbumItem): StatsTopItem {
    const { album } = item;
    return {
      key: album.album ?? "",
      label: album.album ?? "",
      secondary: album.artist,
      play_count: 0,
      minutes: 0,
      excluded: false,
      album: null,
      sample_song_id: album.sample_song_id,
      art_embedded: album.art_embedded,
      art_automatic: album.art_automatic,
      art_manual: album.art_manual,
      year: album.year,
      rating: album.rating,
      movement: item.movement as StatsTopItem["movement"],
      previous_rank: item.previous_rank,
      peak_rank: item.peak_rank,
      weeks_on_chart: item.weeks_on_chart,
    };
  }

  async function loadCuratedData() {
    isLoading = true;
    try {
      const [top, added, featured, mixes] = await Promise.all([
        invoke<TopAlbumItem[]>("get_top_albums", { limit: 10 }),
        invoke<HomeItem[]>("get_recently_added", { limit: 10 }),
        invoke<HomeItem[]>("get_featured_albums", { limit: 5 }),
        invoke<DailyMixSummary[]>("get_daily_mixes"),
      ]);
      topAlbums = top.map(toStatsTopItem);
      topAlbumsPeriodStart = top[0]?.period_start ?? null;
      recentlyAdded = added;
      featuredAlbums = featured;
      dailyMixes = mixes;
    } catch (err) {
      console.error("Failed to load curated data:", err);
    } finally {
      isLoading = false;
    }
  }

  async function playDailyMix(mixId: number, shuffle: boolean) {
    try {
      const songs = await invoke<Song[]>("get_daily_mix_songs", { mixId });
      if (songs.length === 0) return;
      const ids = songs.map((s) => s.id);
      if (shuffle) {
        for (let i = ids.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1));
          [ids[i], ids[j]] = [ids[j], ids[i]];
        }
      }
      playerStore.playSongs(
        ids,
        0,
        undefined,
        undefined,
        i18n.t("home.dailyMixName", { number: mixId }),
      );
    } catch (err) {
      console.error("Failed to play daily mix:", err);
    }
  }

  async function saveDailyMixAsPlaylist(mixId: number) {
    try {
      const created = await invoke<Playlist>("save_daily_mix_as_playlist", {
        mixId,
        name: i18n.t("home.dailyMixName", { number: mixId }),
      });
      await playlistsStore.refreshPlaylists();
      toastStore.show(i18n.t("home.dailyMixSaved", { name: created.name }), "info");
    } catch (err) {
      console.error("Failed to save daily mix as playlist:", err);
      toastStore.show(String(err), "error");
    }
  }

  onMount(() => {
    loadCuratedData();

    const unlistenScan = listen<ScanProgress>("scan-progress", (event) => {
      if (event.payload.phase === "done") loadCuratedData();
    });

    const unlistenLibrary = listen("library-changed", () => {
      clearTimeout(libraryChangedDebounce);
      libraryChangedDebounce = setTimeout(loadCuratedData, 500);
    });

    // Top Albums leaves out albums excluded from stats.
    const unlistenExclusions = listen("stats-exclusions-changed", () => loadCuratedData());

    const unlistenAlbumStats = listen<AlbumStatsPayload>("album-stats-changed", (event) => {
      if (typeof event.payload.rating !== "number") return;
      for (const item of topAlbums) {
        if (sameAlbum(item.label, event.payload.album)) {
          item.rating = event.payload.rating;
        }
      }
      for (const item of featuredAlbums) {
        if (item.type === "album" && sameAlbum(item.album.album, event.payload.album)) {
          item.album.rating = event.payload.rating;
        }
      }
      for (const item of recentlyAdded) {
        if (item.type === "album" && sameAlbum(item.album.album, event.payload.album)) {
          item.album.rating = event.payload.rating;
        }
      }
    });

    daypartPollTimer = setInterval(() => {
      daypartBucket = getDaypartBucket();
    }, 60_000);

    return () => {
      clearTimeout(libraryChangedDebounce);
      clearInterval(daypartPollTimer);
      unlistenScan.then((fn) => fn());
      unlistenLibrary.then((fn) => fn());
      unlistenExclusions.then((fn) => fn());
      unlistenAlbumStats.then((fn) => fn());
    };
  });
</script>

{#if navigationStore.selectedDailyMixId !== null}
  <DailyMixDetailView mixId={navigationStore.selectedDailyMixId} />
{:else}
  <div class="flex flex-col h-full w-full bg-brand-main overflow-hidden">
    <div class="flex-1 overflow-y-auto pb-dock" use:rememberScroll={"home"}>
      {#if !showEmptyWelcome}
        <div class="px-6 pt-6">
          <h1
            class="text-3xl @xl:text-4xl font-heading font-bold text-brand-text-primary leading-snug py-0.5"
          >
            {timeOfDayGreeting}
          </h1>
        </div>
      {/if}

      <div class="px-6 pt-4 space-y-12">
        <LibraryFolderSuggestions />
        {#if isLoading}
          <div class="flex items-center justify-center h-64">
            <div class="text-brand-text-secondary">{i18n.t("home.loading")}</div>
          </div>
        {:else}
          <PinnedRow />

          {#if dailyMixes.length > 0}
            <CardSection title={i18n.t("home.dailyMixes")}>
              {#each dailyMixes as mix (mix.id)}
                {@const covers = songsToCoverStack(mix.coverSongs)}
                {@const mixTheme = getPlaylistCardTheme("daypart")}
                <PlaylistCardShell
                  onClick={() => navigationStore.viewDailyMix(mix.id)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    dailyMixMenu = { x: e.clientX, y: e.clientY, mix };
                  }}
                  title={i18n.t("home.dailyMixName", { number: mix.id })}
                  subtitleLabel={mix.seedArtists.join(", ")}
                  updatedLabel=""
                  trackCount={mix.songCount}
                  countLabel=""
                >
                  {#snippet cover()}
                    <PlaylistCoverFrame gradientClass={mixTheme.gradientClass}>
                      {#if covers.length > 0}
                        <CoverStack {covers} hoverEffect sizeClass="w-[82%] h-[82%]" />
                      {:else}
                        {@const MixIcon = mixTheme.icon}
                        <MixIcon class="w-10 h-10 {mixTheme.iconColorClass}" />
                      {/if}
                    </PlaylistCoverFrame>
                  {/snippet}
                </PlaylistCardShell>
              {/each}
            </CardSection>
          {/if}

          {#if topAlbums.length > 0 || featuredAlbums.length > 0 || recentlyAdded.length > 0}
            <div class="grid grid-cols-1 @5xl:grid-cols-2 gap-8">
              {#if recentlyAdded.length > 0}
                <HomeRowList
                  title={i18n.t("home.recentlyAdded")}
                  items={recentlyAdded}
                  variant="added"
                  onHeaderClick={() => navigationStore.viewAutoPlaylist({ kind: "recently_added" })}
                />
              {/if}
              {#if topAlbums.length > 0}
                <TopTenList
                  title={i18n.t("home.topAlbums")}
                  titleSuffix={topAlbumsRange}
                  items={topAlbums}
                  kind="album"
                  secondaryFallback={i18n.t("collection.variousArtists")}
                  showDuration={false}
                  onHeaderClick={() => {
                    navigationStore.activeTab = "stats";
                  }}
                />
              {:else if featuredAlbums.length > 0}
                <HomeRowList
                  title={i18n.t("home.exploreLibrary")}
                  items={featuredAlbums}
                  variant="added"
                />
              {/if}
            </div>
          {/if}

          {#if showEmptyWelcome}
            <div class="flex items-center justify-center min-h-[65vh] py-8">
              <LibraryWelcome />
            </div>
          {/if}
        {/if}
      </div>
    </div>
  </div>

  {#if dailyMixMenu}
    {@const menuMix = dailyMixMenu.mix}
    {@const menuTitle = i18n.t("home.dailyMixName", { number: menuMix.id })}
    <ContextMenu
      x={dailyMixMenu.x}
      y={dailyMixMenu.y}
      onClose={() => {
        dailyMixMenu = null;
      }}
    >
      <div
        class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
      >
        {menuTitle}
      </div>
      <ContextMenuItem
        icon={Play}
        accent
        label={i18n.t("artistDetail.playAll")}
        onclick={() => {
          dailyMixMenu = null;
          void playDailyMix(menuMix.id, false);
        }}
      />
      <ContextMenuItem
        icon={Shuffle}
        label={i18n.t("home.dailyMixShuffle")}
        onclick={() => {
          dailyMixMenu = null;
          void playDailyMix(menuMix.id, true);
        }}
      />
      <ContextMenuDivider />
      <ContextMenuItem
        icon={ListPlus}
        label={i18n.t("home.dailyMixSaveAsPlaylist")}
        onclick={() => {
          dailyMixMenu = null;
          void saveDailyMixAsPlaylist(menuMix.id);
        }}
      />
    </ContextMenu>
  {/if}
{/if}

<style>
  :global(.home-view-scroll) {
    scrollbar-width: thin;
    scrollbar-color: var(--color-border) transparent;
  }
  :global(.home-view-scroll::-webkit-scrollbar) {
    width: 6px;
  }
  :global(.home-view-scroll::-webkit-scrollbar-track) {
    background: transparent;
  }
  :global(.home-view-scroll::-webkit-scrollbar-thumb) {
    background: var(--color-border);
    border-radius: 3px;
  }
</style>
