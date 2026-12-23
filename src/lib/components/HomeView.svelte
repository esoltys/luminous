<script lang="ts">
  import { sameAlbum } from "$lib/utils/albumKey";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { navigationStore } from "../stores/navigation.svelte";
  import { appSettingsStore } from "../stores/appSettings.svelte";
  import {
    ListPlusIcon as ListPlus,
    PlayIcon as Play,
    ArrowsClockwiseIcon as RefreshCw,
  } from "phosphor-svelte";
  import type {
    AutoPlaylistItem,
    MixSummary,
    HomeItem,
    Playlist,
    PlaylistItem,
    Song,
    StatsTopItem,
    TopAlbumItem,
    ScanProgress,
    DiscoverFeedbackKind,
    DiscoverRecommendation,
    DiscoverResponse,
  } from "../types";
  import type { AlbumStatsPayload } from "../utils/stats";
  import { playerStore } from "../stores/player.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { prefs, type CollectionViewMode } from "../stores/prefs.svelte";
  import { parseCollectionViewMode } from "../utils/viewMode";
  import { toastStore } from "../stores/toast.svelte";
  import HomeRowList from "./HomeRowList.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import TopTenList from "./TopTenList.svelte";
  import PinnedRow from "./PinnedRow.svelte";
  import CardSection from "./CardSection.svelte";
  import PlaylistCardShell from "./PlaylistCardShell.svelte";
  import PlaylistRowShell from "./PlaylistRowShell.svelte";
  import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";
  import CoverStack from "./CoverStack.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import MixDetailView from "./MixDetailView.svelte";
  import DiscoverArtistCard from "./DiscoverArtistCard.svelte";
  import AutoPlaylistCard from "./AutoPlaylistCard.svelte";
  import AutoPlaylistRowCard from "./AutoPlaylistRowCard.svelte";
  import { songsToCoverStack } from "../utils/covers";
  import { getMixSubtitle, getMixThemeKind, getMixTitle } from "../utils/mixes";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import {
    getPlaylistDisplayName,
    isSystemAutoPlaylist,
    queueAutoPlaylistAsPlaylist,
  } from "../utils/playlist";
  import LibraryWelcome from "./LibraryWelcome.svelte";
  import LibraryFolderSuggestions from "./LibraryFolderSuggestions.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { withFailureToast, showError } from "../utils/actionError";
  import { rememberScroll } from "../utils/scrollMemory";
  import { getDaypartBucket } from "../utils/daypart";
  import { formatRelativeDate, formatWeekRange } from "../utils/date";
  import { provideCardAppearance, useCardAppearance } from "../utils/cardAppearance";

  // Home drops the filled, bordered box from every tile and list row beneath it (#2044).
  provideCardAppearance("plain");
  const appearance = useCardAppearance();

  let topAlbums = $state<StatsTopItem[]>([]);
  let topAlbumsPeriodStart = $state<number | null>(null);
  let recentlyAdded = $state<HomeItem[]>([]);
  let featuredAlbums = $state<HomeItem[]>([]);
  let mixes = $state<MixSummary[]>([]);
  let discoverItems = $state<DiscoverRecommendation[]>([]);
  let discoverOnline = $state(true);
  let discoverLoading = $state(false);
  let discoverViewMode = $derived<CollectionViewMode>(
    parseCollectionViewMode(appSettingsStore.get("home_discover_view") ?? "compact"),
  );
  let mixMenu = $state<{
    x: number;
    y: number;
    title: string;
    onPlay: () => void;
    onSave: () => void;
  } | null>(null);
  let isLoading = $state(true);

  let daypartMixPlaylist = $derived(
    playlistsStore.playlists.find(
      (p) => isSystemAutoPlaylist(p) && p.dynamic_spec?.startsWith("daypart:"),
    ),
  );
  let hasMomentMix = $derived(!!daypartMixPlaylist && daypartMixPlaylist.track_count > 0);
  let libraryChangedDebounce: ReturnType<typeof setTimeout> | undefined;
  let songStatsDebounce: ReturnType<typeof setTimeout> | undefined;

  let showEmptyWelcome = $derived(
    !isLoading && topAlbums.length === 0 && recentlyAdded.length === 0,
  );
  let showMixes = $derived(hasMomentMix || mixes.length > 0);
  let showLibraryRows = $derived(
    topAlbums.length > 0 || featuredAlbums.length > 0 || recentlyAdded.length > 0,
  );
  let showDiscover = $derived(
    prefs.discoverEnabled && (discoverItems.length > 0 || discoverLoading),
  );
  /** The welcome block only takes most of the viewport when nothing follows it
   * (#2939). A new section below it belongs here too. */
  let welcomeFillsView = $derived(!showMixes && !showLibraryRows && !showDiscover);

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
      originalyear: album.originalyear,
      rating: album.rating,
      album_item: album,
      movement: item.movement as StatsTopItem["movement"],
      previous_rank: item.previous_rank,
      peak_rank: item.peak_rank,
      weeks_on_chart: item.weeks_on_chart,
    };
  }

  /** Local library queries only: this gates Home's first paint, so nothing that
   * can wait on the network belongs in it. Reloads swap data in place. */
  async function loadCuratedData() {
    void loadMixes();
    try {
      const [, added, featured] = await Promise.all([
        loadTopAlbums(),
        invoke<HomeItem[]>("get_recently_added", { limit: 10 }),
        invoke<HomeItem[]>("get_featured_albums", { limit: 5 }),
      ]);
      recentlyAdded = added;
      featuredAlbums = featured;
    } catch (err) {
      console.error("Failed to load curated data:", err);
    } finally {
      isLoading = false;
    }
    void loadDiscover(false);
  }

  /** Top Albums follows the week in progress (#2480), so it is reloaded on its
   * own as plays are recorded. Only the newest request's answer is kept. */
  let topAlbumsRequest = 0;
  async function loadTopAlbums() {
    const request = ++topAlbumsRequest;
    const top = await invoke<TopAlbumItem[]>("get_top_albums", { limit: 10 });
    if (request !== topAlbumsRequest) return;
    topAlbums = top.map(toStatsTopItem);
    topAlbumsPeriodStart = top[0]?.period_start ?? null;
  }

  /** With no saved mixes the first build asks ListenBrainz for similar
   * artists, so Mixes fills in on its own. Only the newest request's answer is
   * kept. */
  let mixesRequest = 0;
  async function loadMixes() {
    const request = ++mixesRequest;
    try {
      const loaded = await invoke<MixSummary[]>("get_mixes");
      if (request === mixesRequest) mixes = loaded;
    } catch (err) {
      console.error("Failed to load mixes:", err);
    }
  }

  async function loadDiscover(forceRefresh: boolean) {
    if (!prefs.discoverEnabled) {
      discoverItems = [];
      return;
    }
    if (discoverLoading) return;
    discoverLoading = true;
    try {
      const res = await invoke<DiscoverResponse>("get_discover_recommendations", {
        forceRefresh,
      });
      if (res && Array.isArray(res.items)) {
        discoverItems = res.items;
        discoverOnline = res.online_enabled;
      }
    } catch (err) {
      console.error("Failed to load discover recommendations:", err);
    } finally {
      discoverLoading = false;
    }
  }

  async function playMix(mix: MixSummary) {
    await withFailureToast("play", getMixTitle(mix.kind), async () => {
      const songs = await invoke<Song[]>("get_mix_songs", { mixKey: mix.key });
      if (songs.length === 0) return;
      playerStore.playSongs(
        songs.map((s) => s.id),
        0,
        undefined,
        undefined,
        getMixTitle(mix.kind),
      );
    });
  }

  async function saveMomentMixAsPlaylist(playlistId: number, label: string) {
    try {
      const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId });
      const songIds = items.filter((item) => !!item.song).map((item) => item.song!.id);
      if (songIds.length === 0) return;
      const created = await playlistsStore.createPlaylistWithSongs(label, songIds);
      toastStore.show(i18n.t("home.dailyMixSaved", { name: created.name }), "info");
    } catch (err) {
      console.error("Failed to save moment mix as playlist:", err);
      showError(i18n.t("actionErrors.saveAsPlaylist"), err);
    }
  }

  async function saveMixAsPlaylist(mix: MixSummary) {
    try {
      const created = await invoke<Playlist>("save_mix_as_playlist", {
        mixKey: mix.key,
        name: getMixTitle(mix.kind),
      });
      await playlistsStore.refreshPlaylists();
      toastStore.show(i18n.t("home.dailyMixSaved", { name: created.name }), "info");
    } catch (err) {
      console.error("Failed to save mix as playlist:", err);
      showError(i18n.t("actionErrors.saveAsPlaylist"), err);
    }
  }

  async function handleDiscoverFeedback(
    item: DiscoverRecommendation,
    kind: DiscoverFeedbackKind | null,
  ) {
    try {
      const res = await invoke<DiscoverResponse>("set_discover_feedback", {
        feedback: {
          artist_key: item.artist_key,
          artist_name: item.artist_name,
          musicbrainz_artist_id: item.musicbrainz_artist_id,
          kind,
        },
      });
      if (res && Array.isArray(res.items)) {
        discoverItems = res.items;
      }
    } catch (err) {
      console.error("Failed to save discover feedback:", err);
    }
  }

  onMount(() => {
    const unlistenScan = listen<ScanProgress>("scan-progress", (event) => {
      if (event.payload.phase === "done") loadCuratedData();
    });

    const unlistenLibrary = listen("library-changed", () => {
      clearTimeout(libraryChangedDebounce);
      libraryChangedDebounce = setTimeout(loadCuratedData, 500);
    });

    // A background build replaced the saved or expired mixes.
    const unlistenMixes = listen("mixes-changed", () => loadMixes());

    // Top Albums leaves out albums excluded from stats.
    const unlistenExclusions = listen("stats-exclusions-changed", () => loadCuratedData());

    // A counted play can move this week's chart. The event can't tell a play
    // from a rating or love (every payload carries all the counts, and some
    // carry none), so any change reloads the chart, debounced like
    // library-changed so a burst of them costs one reload.
    const unlistenSongStats = listen("song-stats-changed", () => {
      clearTimeout(songStatsDebounce);
      songStatsDebounce = setTimeout(() => {
        loadTopAlbums().catch((err) => console.error("Failed to load top albums:", err));
      }, 500);
    });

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

    // After the listeners, so a refresh finishing at once isn't missed.
    loadCuratedData();

    daypartPollTimer = setInterval(() => {
      daypartBucket = getDaypartBucket();
    }, 60_000);

    return () => {
      clearTimeout(libraryChangedDebounce);
      clearTimeout(songStatsDebounce);
      clearInterval(daypartPollTimer);
      unlistenScan.then((fn) => fn());
      unlistenLibrary.then((fn) => fn());
      unlistenMixes.then((fn) => fn());
      unlistenExclusions.then((fn) => fn());
      unlistenAlbumStats.then((fn) => fn());
      unlistenSongStats.then((fn) => fn());
    };
  });
</script>

{#if navigationStore.selectedMixKey !== null}
  <MixDetailView mixKey={navigationStore.selectedMixKey} />
{:else}
  <div class="flex flex-col h-full w-full bg-brand-main overflow-hidden">
    <div class="flex-1 overflow-y-auto scroll-layer pb-dock" {@attach rememberScroll("home")}>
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

          <!-- Ahead of every library section: with an empty library, setting one
               up comes before anything a first scan has already filled in. -->
          {#if showEmptyWelcome}
            <div
              data-testid="home-welcome"
              class="flex items-center justify-center py-8 {welcomeFillsView ? 'min-h-[65vh]' : ''}"
            >
              <LibraryWelcome />
            </div>
          {/if}

          {#if showMixes}
            <CardSection
              title={i18n.t("home.mixes")}
              viewMode={prefs.mixesViewMode}
              onViewModeChange={(mode) => prefs.setMixesViewMode(mode)}
            >
              {#snippet children(mode)}
                {#if hasMomentMix && daypartMixPlaylist}
                  {const momentLabel = $derived(getPlaylistDisplayName(daypartMixPlaylist))}
                  {const momentItem: AutoPlaylistItem = $derived({
                    kind: "daypart",
                    playlistId: daypartMixPlaylist.id,
                    updated: daypartMixPlaylist.updated,
                    trackCount: daypartMixPlaylist.track_count,
                  })}
                  {const openMomentMix = $derived(() =>
                    navigationStore.viewAutoPlaylist({
                      kind: "daypart",
                      playlistId: daypartMixPlaylist.id,
                    }),
                  )}
                  {const openMomentMenu = $derived((e: MouseEvent) => {
                    e.preventDefault();
                    mixMenu = {
                      x: e.clientX,
                      y: e.clientY,
                      title: momentLabel,
                      onPlay: () => void queueAutoPlaylistAsPlaylist(momentItem, momentLabel),
                      onSave: () =>
                        void saveMomentMixAsPlaylist(daypartMixPlaylist.id, momentLabel),
                    };
                  })}
                  {#if mode === "rows"}
                    <AutoPlaylistRowCard
                      label={momentLabel}
                      kind="daypart"
                      playlistId={daypartMixPlaylist.id}
                      updated={daypartMixPlaylist.updated}
                      trackCount={daypartMixPlaylist.track_count}
                      onclick={openMomentMix}
                      oncontextmenu={openMomentMenu}
                    />
                  {:else}
                    <AutoPlaylistCard
                      label={momentLabel}
                      kind="daypart"
                      playlistId={daypartMixPlaylist.id}
                      updated={daypartMixPlaylist.updated}
                      trackCount={daypartMixPlaylist.track_count}
                      compact={mode === "compact"}
                      onclick={openMomentMix}
                      oncontextmenu={openMomentMenu}
                    />
                  {/if}
                {/if}
                {#each mixes as mix (mix.key)}
                  {const covers = $derived(songsToCoverStack(mix.coverSongs))}
                  {const mixThemeKind = $derived(getMixThemeKind(mix.kind))}
                  {const mixTheme = $derived(getPlaylistCardTheme(mixThemeKind))}
                  {const title = $derived(getMixTitle(mix.kind))}
                  {const subtitle = $derived(getMixSubtitle(mix))}
                  {const openMixMenu = $derived((e: MouseEvent) => {
                    e.preventDefault();
                    mixMenu = {
                      x: e.clientX,
                      y: e.clientY,
                      title,
                      onPlay: () => void playMix(mix),
                      onSave: () => void saveMixAsPlaylist(mix),
                    };
                  })}
                  {#if mode === "rows"}
                    <PlaylistRowShell
                      onclick={() => navigationStore.viewMix(mix.key)}
                      oncontextmenu={openMixMenu}
                      {title}
                      subtitleLabel={subtitle}
                      updatedLabel={formatRelativeDate(mix.updated)}
                      trackCount={mix.songCount}
                      tintClass={mixTheme.tintClass}
                    >
                      {#snippet cover()}
                        {#if covers.length > 0}
                          <CoverStack {covers} sizeClass="w-full h-full" />
                        {:else}
                          {const MixIcon = $derived(mixTheme.icon)}
                          <MixIcon class="w-5 h-5 {mixTheme.iconColorClass}" />
                        {/if}
                      {/snippet}
                    </PlaylistRowShell>
                  {:else}
                    <PlaylistCardShell
                      onclick={() => navigationStore.viewMix(mix.key)}
                      oncontextmenu={openMixMenu}
                      {title}
                      subtitleLabel={subtitle}
                      updatedLabel=""
                      trackCount={mix.songCount}
                      countLabel=""
                      compact={mode === "compact"}
                    >
                      {#snippet cover()}
                        <PlaylistTemplateCover
                          kind={mixThemeKind}
                          seed={mix.key}
                          {covers}
                          hoverEffect
                          showGlyph={mode !== "compact"}
                        />
                      {/snippet}
                    </PlaylistCardShell>
                  {/if}
                {/each}
              {/snippet}
            </CardSection>
          {/if}

          {#if showLibraryRows}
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

          {#if showDiscover}
            <CardSection
              title={i18n.t("discover.title", {}, "Discover artists")}
              viewMode={discoverViewMode}
              gridClass={discoverViewMode === "compact"
                ? "grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-3"
                : undefined}
              onViewModeChange={(mode) => {
                appSettingsStore.set("home_discover_view", mode);
              }}
            >
              {#snippet headerExtra()}
                {#if discoverOnline}
                  <IconActionButton
                    variant="ghost"
                    size="md"
                    onclick={() => loadDiscover(true)}
                    disabled={discoverLoading}
                    title={i18n.t("discover.refresh", {}, "Refresh recommendations")}
                  >
                    {#snippet icon()}
                      <RefreshCw class="w-4 h-4 {discoverLoading ? 'animate-spin' : ''}" />
                    {/snippet}
                  </IconActionButton>
                {:else}
                  <span class="text-xs text-brand-text-secondary">
                    {i18n.t("discover.offlineCached", {}, "Offline (showing last results)")}
                  </span>
                {/if}
              {/snippet}
              {#snippet children(mode)}
                {#each discoverItems.slice(0, 8) as item (item.artist_key)}
                  <DiscoverArtistCard {item} {mode} onFeedback={handleDiscoverFeedback} />
                {/each}
              {/snippet}
            </CardSection>
          {/if}
        {/if}
      </div>
    </div>
  </div>

  {#if mixMenu}
    {const menu = $derived(mixMenu)}
    <ContextMenu
      x={menu.x}
      y={menu.y}
      onClose={() => {
        mixMenu = null;
      }}
    >
      <div
        class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
      >
        {menu.title}
      </div>
      <ContextMenuItem
        icon={Play}
        accent
        label={i18n.t("artistDetail.playAll")}
        onclick={() => {
          mixMenu = null;
          menu.onPlay();
        }}
      />
      <ContextMenuItem
        icon={ListPlus}
        label={i18n.t("home.dailyMixSaveAsPlaylist")}
        onclick={() => {
          mixMenu = null;
          menu.onSave();
        }}
      />
    </ContextMenu>
  {/if}
{/if}
