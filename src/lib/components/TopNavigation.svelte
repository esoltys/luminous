<script lang="ts">
  import { smartBuilderStore } from "../stores/smartBuilder.svelte";
  import { songDisplayTitle } from "../utils/songTitle";
  import IconActionButton from "./IconActionButton.svelte";
  import Button from "./Button.svelte";
  import {
    ListIcon as Menu,
    CaretLeftIcon as ChevronLeft,
    CaretRightIcon as ChevronRight,
    MagnifyingGlassIcon as Search,
    FolderOpenIcon as FolderOpen,
    FolderIcon,
    UserIcon as User,
    DiscIcon as Disc,
    GearIcon as Settings,
    QuestionIcon as HelpCircle,
    PlaylistIcon as ListMusic,
    MusicNotesIcon as Music,
    ClockCounterClockwiseIcon as History,
    SparkleIcon as Sparkles,
    ArrowUpIcon as ArrowUp,
  } from "phosphor-svelte";
  import X from "./XIcon.svelte";
  import {
    parseSearchRules,
    hasAdvancedSearchTerms,
    FILTER_HINT_FIELDS,
  } from "../utils/filterParser";
  import { invoke } from "@tauri-apps/api/core";
  import { collectionStore } from "../stores/collection.svelte";
  import { onDevScreenHooks } from "../scripting/devHooks";
  import { navigationStore, type AutoPlaylistRef } from "../stores/navigation.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { openerStore } from "../stores/opener.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { updaterStore } from "../stores/updater.svelte";
  import { filesStore } from "../stores/files.svelte";
  import { radioStore, mergeStationSuggestions } from "../stores/radio.svelte";
  import type { FolderSearchResult, RadioDirectoryStation, RecentSearchItem } from "../types";
  import { parseFileFilter } from "./files/fileFilter";
  import { shouldSkipGlobalShortcut } from "../utils/globalShortcuts";
  import { resolveArtistPortraitUrl } from "../utils/covers";
  import {
    autoPlaylistRefFromPlaylist,
    getAutoPlaylistSubtitle,
    getPlaylistDisplayName,
  } from "../utils/playlist";
  import CoverArt from "./CoverArt.svelte";
  import StationFavicon from "./radio/StationFavicon.svelte";
  import FavouriteCornerFlag from "./FavouriteCornerFlag.svelte";
  import AppLogo from "./AppLogo.svelte";
  import AreaPatternLayer from "./AreaPatternLayer.svelte";
  import { fade } from "../utils/motion";
  import { MAX_SEARCH_SUGGESTIONS_PER_CATEGORY } from "../constants";

  let searchInput: HTMLInputElement | undefined;
  let searchContainerRef: HTMLDivElement | undefined;
  let searchDropdownRef: HTMLDivElement | undefined = $state();
  let isSearchFocused = $state(false);

  // Fills the Settings or Help button while its page is showing.
  const CURRENT_PAGE_CLASS =
    "aria-[current=page]:bg-brand-accent! aria-[current=page]:text-brand-accent-contrast!";

  const hasUpdate = $derived(
    updaterStore.updateAvailable || updaterStore.installStatus === "ready-to-restart",
  );
  // The update marker is only drawn, so the button's name has to say it too.
  const settingsLabel = $derived(
    hasUpdate
      ? `${i18n.t("sidebar.settings")} (${i18n.t("settings.updateAvailable")})`
      : i18n.t("sidebar.settings"),
  );

  const isFilesFilterMode = $derived(filesStore.isFilteringFolder);
  // An album or artist page shows its own matches, so a library-wide count
  // beside the query would contradict what is under it.
  const isDetailPageFiltered = $derived(
    navigationStore.activeTab === "collection" &&
      (navigationStore.selectedAlbumName !== null || navigationStore.selectedArtistName !== null),
  );
  const parsedFilesFilter = $derived(parseFileFilter(filesStore.filterQuery));
  const libraryEscapeQuery = $derived(parsedFilesFilter.freeText.trim());

  function toggleFilterToken(token: string) {
    const current = filesStore.filterQuery.trim();
    const parts = current ? current.split(/\s+/) : [];
    const idx = parts.findIndex((p) => p.toLowerCase() === token.toLowerCase());
    if (idx >= 0) {
      parts.splice(idx, 1);
    } else {
      parts.push(token);
    }
    filesStore.filterQuery = parts.length > 0 ? `${parts.join(" ")} ` : "";
    searchInput?.focus();
  }

  function searchWholeLibrary(query: string) {
    const q = query.trim();
    if (!q) return;
    isSearchFocused = false;
    navigationStore.searchLibrary(q);
    // After leaving, so Back returns to the filtered folder.
    filesStore.clearFilter();
  }

  function openSearchedFolder(folder: FolderSearchResult) {
    navigationStore.viewFiles(folder.source, folder.path);
    isSearchFocused = false;
  }

  // Typing fires a real IPC round-trip (search_songs, FTS5) per keystroke —
  // debounce it so a fast typist doesn't queue up one backend query per
  // character. Enter/clear/recent-search selection call search() directly
  // and bypass this.
  const SEARCH_DEBOUNCE_MS = 200;
  let searchDebounceTimer: ReturnType<typeof setTimeout> | undefined;
  function debouncedSearch(query: string) {
    clearTimeout(searchDebounceTimer);
    searchDebounceTimer = setTimeout(() => {
      // Navigating replaces the query: what was typed on the departed view
      // must not land on this one.
      if (collectionStore.searchQuery === query) void collectionStore.search(query);
    }, SEARCH_DEBOUNCE_MS);
  }
  // A search typed just before the bar unmounts must not land afterwards.
  $effect(() => () => clearTimeout(searchDebounceTimer));

  // Stations group (#2007): directory matches follow the search text on the same
  // debounce as song search. `field:value` filter queries are library-only — the
  // directory index would read them as plain words and return unrelated stations.
  const stationQuery = $derived.by(() => {
    const q = collectionStore.searchQuery.trim();
    return q && !q.includes(":") && !hasAdvancedSearchTerms(q) ? q : "";
  });
  $effect(() => {
    const q = stationQuery;
    if (!q || isFilesFilterMode) {
      radioStore.clearGlobalSearchStations();
      return;
    }
    const timer = setTimeout(() => void radioStore.searchStationsGlobal(q), SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  const matchingStations = $derived(
    stationQuery
      ? mergeStationSuggestions(
          radioStore.savedStations,
          radioStore.globalSearchStations,
          stationQuery,
          MAX_SEARCH_SUGGESTIONS_PER_CATEGORY,
        )
      : [],
  );

  function stationSubtitle(station: RadioDirectoryStation): string {
    const label = i18n.t("radio.stationLabel");
    const where = station.country || station.countrycode;
    return where ? `${label} • ${where}` : label;
  }

  function openStationResult(station: RadioDirectoryStation) {
    void radioStore.playStation(station);
    collectionStore.addRecentSearch({
      kind: "station",
      title: station.name || i18n.t("radio.unnamedStation"),
      subtitle: stationSubtitle(station),
      artUrl: station.favicon || null,
      entityId: station.stationuuid,
    });
    isSearchFocused = false;
  }

  // Dev and capture-build entry points for scripted captures (src/lib/scripting/screens.ts).
  $effect(() => {
    if (!import.meta.env.DEV && import.meta.env.MODE !== "capture") return;
    return onDevScreenHooks((hook) => [
      hook("search", async (query) => {
        collectionStore.searchQuery = query;
        isSearchFocused = true;
        await collectionStore.search(query);
      }),
      hook("closeSearch", () => {
        clearSearch();
        isSearchFocused = false;
      }),
    ]);
  });

  function focusFirstSearchResult() {
    const first = searchDropdownRef?.querySelector<HTMLElement>(".search-result-item");
    first?.focus();
  }

  function handleSearchInputKeyDown(e: KeyboardEvent) {
    if (e.key === "ArrowDown" && isSearchFocused) {
      e.preventDefault();
      focusFirstSearchResult();
    }
  }

  // Roving keyboard navigation between result rows in the dropdown
  function handleSearchResultKeyDown(e: KeyboardEvent) {
    const items = searchDropdownRef
      ? Array.from(searchDropdownRef.querySelectorAll<HTMLElement>(".search-result-item"))
      : [];
    const currentIndex = items.indexOf(e.target as HTMLElement);
    if (currentIndex === -1) return;

    if (e.key === "ArrowDown") {
      e.preventDefault();
      items[currentIndex + 1]?.focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (currentIndex === 0) {
        searchInput?.focus();
      } else {
        items[currentIndex - 1]?.focus();
      }
    }
  }

  let matchingPlaylists = $derived.by(() => {
    const query = collectionStore.searchQuery.trim().toLowerCase();
    if (!query) return [];

    const results: Array<
      | { type: "auto"; id: string; label: string; subtitle: string; ref: AutoPlaylistRef }
      | { type: "custom"; id: number; label: string; subtitle: string }
    > = [];

    const favLabel = i18n.t("playlists.autoFavourites", {}, "Favourite Songs");
    if (
      favLabel.toLowerCase().includes(query) ||
      "favourites".includes(query) ||
      "favorites".includes(query)
    ) {
      results.push({
        type: "auto",
        id: "auto:favourites",
        label: favLabel,
        subtitle: i18n.t("playlists.autoPlaylistLabel"),
        ref: { kind: "favourites" },
      });
    }

    const recLabel = i18n.t("playlists.autoRecentlyAdded", {}, "Recently added");
    if (
      recLabel.toLowerCase().includes(query) ||
      "recently added".includes(query) ||
      "recent".includes(query)
    ) {
      results.push({
        type: "auto",
        id: "auto:recently_added",
        label: recLabel,
        subtitle: i18n.t("playlists.autoPlaylistLabel"),
        ref: { kind: "recently_added" },
      });
    }

    const histLabel = i18n.t("playlists.autoHistory", {}, "History");
    if (histLabel.toLowerCase().includes(query) || "history".includes(query)) {
      results.push({
        type: "auto",
        id: "auto:history",
        label: histLabel,
        subtitle: i18n.t("playlists.autoPlaylistLabel"),
        ref: { kind: "history" },
      });
    }

    // Materialized playlists (genre, decade, custom)
    for (const p of playlistsStore.playlists) {
      if (!p || !p.name) continue;
      const nameLower = p.name.toLowerCase();
      if (nameLower === "queue") continue;
      const specLower = (p.dynamic_spec || "").toLowerCase();
      if (nameLower.includes(query) || specLower.includes(query)) {
        const autoRef = autoPlaylistRefFromPlaylist(p);
        if (autoRef) {
          if (autoRef.kind === "missing_musicbrainz" && !picardStore.missingPlaylistEnabled) {
            continue;
          }
          const typeSubtitle = getAutoPlaylistSubtitle(autoRef);
          const subtitle =
            autoRef.kind === "missing_musicbrainz"
              ? typeSubtitle
              : `${i18n.t("playlists.autoPlaylistLabel")} • ${typeSubtitle}`;
          results.push({
            type: "auto",
            id: `auto:${autoRef.kind}:${p.id}`,
            label: getPlaylistDisplayName(p),
            subtitle,
            ref: autoRef,
          });
        } else {
          results.push({
            type: "custom",
            id: p.id,
            label: p.name,
            subtitle: i18n.t("playlists.playlistTypeLabel"),
          });
        }
      }
    }

    return results;
  });

  function handleKeyDown(e: KeyboardEvent) {
    const keyLower = e.key.toLowerCase();
    if (
      ((e.ctrlKey || e.metaKey) &&
        !e.altKey &&
        !e.shiftKey &&
        (keyLower === "l" || keyLower === "f")) ||
      (e.key === "/" && !e.ctrlKey && !e.metaKey && !e.altKey && !shouldSkipGlobalShortcut(e))
    ) {
      e.preventDefault();
      searchInput?.focus();
      searchInput?.select();
      isSearchFocused = true;
      return;
    }

    if (e.key === "Escape") {
      if (isFilesFilterMode && filesStore.filterQuery !== "") {
        e.preventDefault();
        filesStore.clearFilter();
      }
      if (isSearchFocused || document.activeElement === searchInput) {
        e.preventDefault();
        isSearchFocused = false;
        searchInput?.blur();
      }
    }

    if (e.key === "BrowserBack") {
      e.preventDefault();
      navigationStore.goBack();
    } else if (e.key === "BrowserForward") {
      e.preventDefault();
      navigationStore.goForward();
    }
  }

  // Mouse side (thumb) buttons
  function handleMouseUp(e: MouseEvent) {
    if (e.button === 3) {
      e.preventDefault();
      navigationStore.goBack();
    } else if (e.button === 4) {
      e.preventDefault();
      navigationStore.goForward();
    }
  }

  function handleWindowMouseDown(e: MouseEvent) {
    if (searchContainerRef && !searchContainerRef.contains(e.target as Node)) {
      isSearchFocused = false;
    }
  }

  function handleSearch(e: Event) {
    e.preventDefault();
    if (isFilesFilterMode) {
      isSearchFocused = false;
      return;
    }
    clearTimeout(searchDebounceTimer);
    const q = collectionStore.searchQuery.trim();
    if (q) {
      collectionStore.addRecentSearch({
        kind: "query",
        title: q,
        query: q,
        subtitle: i18n.t("topNav.searchQuerySubtitle", {}, "Search query"),
      });
      collectionStore.search(q);
    }
    isSearchFocused = false;
  }

  function selectRecentSearch(item: RecentSearchItem) {
    if (item.kind === "artist") {
      navigationStore.viewArtist(item.title);
    } else if (item.kind === "album") {
      navigationStore.viewAlbum(item.title);
    } else if (item.kind === "playlist" && item.entityId) {
      navigationStore.viewPlaylist(Number(item.entityId));
    } else if (item.kind === "station" && item.entityId) {
      void radioStore.playStationByUuid(String(item.entityId), item.title);
    } else if (item.kind === "song" && item.query) {
      navigationStore.viewAlbum(
        item.query,
        item.entityId !== undefined ? Number(item.entityId) : undefined,
      );
    } else {
      collectionStore.searchQuery = item.query || item.title;
      collectionStore.search(item.query || item.title);
    }
    collectionStore.addRecentSearch({
      kind: item.kind,
      title: item.title,
      subtitle: item.subtitle,
      query: item.query,
      artUrl: item.artUrl,
      entityId: item.entityId,
    });
    isSearchFocused = false;
  }

  function clearSearch() {
    clearTimeout(searchDebounceTimer);
    collectionStore.searchQuery = "";
    collectionStore.search("");
  }
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onmouseup={handleMouseUp}
  onmousedown={handleWindowMouseDown}
/>

<header
  data-walkthrough-target="top-navigation"
  in:fade={{ duration: 200 }}
  class="w-full h-20 bg-brand-sidebar flex items-center px-6 gap-6 z-50 overflow-visible {themeStore.isGlassTheme
    ? 'glass-surface'
    : ''}"
>
  <!-- Shadow layer for the glass theme only; see .header-shadow (#1655). -->
  {#if themeStore.isGlassTheme}
    <div class="header-shadow" aria-hidden="true"></div>
  {/if}
  <AreaPatternLayer area="topBar" />
  <div class="flex items-center gap-2">
    {#if !windowLayoutStore.isSidebarAutoCollapsed}
      <button
        onclick={() => windowLayoutStore.toggleSidebarCompact()}
        class="p-2 rounded-lg text-brand-text-secondary hover:bg-brand-main hover:text-brand-text-primary transition-colors"
        title={i18n.t("topNav.toggleSidebarCompact", {}, "Toggle sidebar (compact / expanded)")}
      >
        <Menu class="w-5 h-5" />
      </button>
    {/if}
    <!-- Back/forward drop first as the header narrows (issue #413): secondary
         to search and the sidebar toggle, and browser-history-style nav is
         least missed when space is tight. -->
    <div class="hidden md:flex items-center gap-2">
      <button
        onclick={() => navigationStore.goBack()}
        disabled={!navigationStore.canGoBack}
        class="p-2 rounded-lg text-brand-text-secondary hover:bg-brand-main hover:text-brand-text-primary disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
        title={i18n.t("topNav.goBack")}
      >
        <ChevronLeft class="w-5 h-5 rtl:rotate-180" />
      </button>
      <button
        onclick={() => navigationStore.goForward()}
        disabled={!navigationStore.canGoForward}
        class="p-2 rounded-lg text-brand-text-secondary hover:bg-brand-main hover:text-brand-text-primary disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
        title={i18n.t("topNav.goForward")}
      >
        <ChevronRight class="w-5 h-5 rtl:rotate-180" />
      </button>
    </div>
  </div>

  <!-- Search + Open share the width search alone used to take, so adding the
       button shrinks the search box rather than pushing the header wider. -->
  <div class="flex-1 max-w-2xl flex items-center gap-3 min-w-0">
    <div bind:this={searchContainerRef} class="relative flex-1 min-w-0">
      <form
        onsubmit={handleSearch}
        class="w-full flex items-center gap-3 bg-brand-main rounded-lg px-4 py-2 border border-brand-border focus-within:border-brand-accent focus-within:transition-colors duration-150"
      >
        <Search class="w-4 h-4 text-brand-text-secondary flex-shrink-0" />
        <input
          bind:this={searchInput}
          value={isFilesFilterMode ? filesStore.filterQuery : collectionStore.searchQuery}
          onfocus={() => {
            isSearchFocused = true;
          }}
          oninput={(e) => {
            const val = (e.target as HTMLInputElement).value;
            isSearchFocused = true;
            if (isFilesFilterMode) {
              filesStore.filterQuery = val;
            } else {
              collectionStore.searchQuery = val;
              debouncedSearch(val);
            }
          }}
          onkeydown={handleSearchInputKeyDown}
          type="text"
          placeholder={isFilesFilterMode
            ? i18n.t("files.filterPlaceholder", {
                folder: filesStore.activeFolderTitle || i18n.t("sidebar.files"),
              })
            : i18n.t("topNav.searchPlaceholder")}
          class="flex-1 bg-transparent text-brand-text-primary text-sm focus:outline-none placeholder-brand-text-secondary/50"
        />

        {#if isFilesFilterMode}
          {#if filesStore.filterQuery.trim() !== ""}
            <span
              class="text-[10px] chip-neutral px-1.5 py-0.5 rounded font-mono flex-shrink-0 select-none"
              data-testid="files-filter-badge"
            >
              {i18n.t("files.filterCountBadge", {
                matched: filesStore.filterMatchCount,
                total: filesStore.filterTotalCount,
              })}
            </span>
            <button
              type="button"
              onclick={() => filesStore.clearFilter()}
              class="p-1 text-brand-text-secondary hover:text-brand-accent-text transition-colors flex-shrink-0 font-bold leading-none text-sm"
              title={i18n.t("files.clearFilter")}
              aria-label={i18n.t("files.clearFilter")}
            >
              ✕
            </button>
          {/if}
        {:else if collectionStore.searchLoading}
          <div
            class="animate-spin rounded-full h-4 w-4 border-2 border-brand-accent border-t-transparent flex-shrink-0"
            title={i18n.t("topNav.searching")}
          ></div>
        {:else if collectionStore.searchQuery}
          {#if !isDetailPageFiltered}
            <span
              class="text-[10px] chip-neutral px-1.5 py-0.5 rounded font-mono flex-shrink-0 select-none"
            >
              {i18n.plural("topNav.tracksCount", collectionStore.searchResults.length)}
            </span>
          {/if}
          <IconActionButton
            variant="ghost"
            size="sm"
            onclick={clearSearch}
            title={i18n.t("topNav.clearSearch")}
          >
            {#snippet icon()}<X class="w-3.5 h-3.5" />{/snippet}
          </IconActionButton>
        {/if}
      </form>

      {#if isSearchFocused}
        <div
          bind:this={searchDropdownRef}
          class="absolute left-0 right-0 top-full mt-2 bg-brand-sidebar rounded-xl border border-brand-border shadow-2xl p-3 z-50 max-h-96 overflow-y-auto"
        >
          {#if isFilesFilterMode}
            <div
              class="p-2.5 rounded-xl bg-brand-main/60 border border-brand-border/40 text-xs text-brand-text-secondary"
            >
              <div class="font-semibold text-brand-text-primary mb-2">
                {i18n.t("files.filterHelpTitle")}
              </div>
              <div class="space-y-1.5 text-[11px]">
                <div class="flex items-center flex-wrap gap-1.5">
                  <span class="font-medium text-brand-text-secondary min-w-12">
                    {i18n.t("files.filterHelpTypeLabel")}
                  </span>
                  {#each ["ext:flac", "ext:cue", "ext:md", "ext:jpg"] as token (token)}
                    <button
                      type="button"
                      onclick={() => toggleFilterToken(token)}
                      class="font-mono bg-brand-sidebar hover:bg-brand-accent/20 text-brand-text-primary px-1.5 py-0.5 rounded border border-brand-border/50 transition-colors"
                    >
                      {token}
                    </button>
                  {/each}
                </div>
                <div class="flex items-center flex-wrap gap-1.5">
                  <span class="font-medium text-brand-text-secondary min-w-12">
                    {i18n.t("files.filterHelpStatusLabel")}
                  </span>
                  {#each ["status:library", "status:unscanned"] as token (token)}
                    <button
                      type="button"
                      onclick={() => toggleFilterToken(token)}
                      class="font-mono bg-brand-sidebar hover:bg-brand-accent/20 text-brand-text-primary px-1.5 py-0.5 rounded border border-brand-border/50 transition-colors"
                    >
                      {token}
                    </button>
                  {/each}
                </div>
              </div>
            </div>
            {#if libraryEscapeQuery}
              <div class="mt-2 pt-2 border-t border-brand-border/40">
                <div
                  role="button"
                  tabindex="0"
                  onclick={() => searchWholeLibrary(libraryEscapeQuery)}
                  onkeydown={(e) => {
                    if (e.key === "Enter") searchWholeLibrary(libraryEscapeQuery);
                    else handleSearchResultKeyDown(e);
                  }}
                  class="search-result-item group flex items-center gap-2.5 p-2 rounded-lg hover:bg-brand-main/80 transition-colors text-xs text-brand-text-secondary hover:text-brand-text-primary focus:outline-none focus:ring-2 focus:ring-brand-accent"
                  data-testid="files-search-whole-library"
                >
                  <Search
                    class="w-4 h-4 shrink-0 text-brand-text-secondary group-hover:text-brand-accent-text"
                  />
                  <span class="truncate">
                    {i18n.t("files.searchWholeLibraryFor", { query: libraryEscapeQuery })}
                  </span>
                </div>
              </div>
            {/if}
          {:else}
            {#if hasAdvancedSearchTerms(collectionStore.searchQuery)}
              <button
                type="button"
                onclick={() => {
                  const rules = parseSearchRules(collectionStore.searchQuery);
                  smartBuilderStore.open(rules);
                  isSearchFocused = false;
                }}
                class="w-full flex items-center justify-between p-2.5 mb-2.5 rounded-xl bg-brand-accent/10 border border-brand-accent/40 hover:bg-brand-accent/20 transition-all text-start group"
              >
                <div class="flex items-center gap-2.5">
                  <div class="p-1.5 rounded-lg bg-brand-accent text-brand-accent-contrast">
                    <Sparkles class="w-4 h-4" />
                  </div>
                  <div>
                    <div
                      class="text-xs font-bold text-brand-text-primary group-hover:text-brand-accent-text transition-colors"
                    >
                      {i18n.t("topNav.createSmartPlaylistFromSearch")}
                    </div>
                    <div class="text-[11px] text-brand-text-secondary">
                      {i18n.t("topNav.createSmartPlaylistFromSearchHint")}
                    </div>
                  </div>
                </div>
                <span class="text-xs font-semibold text-brand-accent-text group-hover:underline">
                  {i18n.t("topNav.openBuilder")}
                </span>
              </button>
            {/if}

            {#if collectionStore.searchQuery.includes(":")}
              <div
                class="p-2.5 mb-2.5 rounded-xl bg-brand-main/60 border border-brand-border/40 text-xs text-brand-text-secondary"
              >
                <div class="font-semibold text-brand-text-primary mb-1 flex items-center gap-1">
                  <span>{i18n.t("topNav.filterSyntaxHint")}</span>
                </div>
                <div class="space-y-0.5 text-[11px]">
                  <div>
                    <span class="font-medium text-brand-text-primary">
                      {i18n.t("topNav.filterFieldsLabel")}
                    </span>
                    {#each FILTER_HINT_FIELDS as field, i (field)}
                      <code dir="ltr" class="bg-brand-sidebar px-1 rounded">{field}</code>{i <
                      FILTER_HINT_FIELDS.length - 1
                        ? ","
                        : ""}
                    {/each}
                  </div>
                  <div>
                    <span class="font-medium text-brand-text-primary">
                      {i18n.t("topNav.filterOperatorsLabel")}
                    </span> <code dir="ltr" class="bg-brand-sidebar px-1 rounded">=</code>
                    <code dir="ltr" class="bg-brand-sidebar px-1 rounded">!=</code>
                    <code dir="ltr" class="bg-brand-sidebar px-1 rounded">&gt;</code>
                    <code dir="ltr" class="bg-brand-sidebar px-1 rounded">&gt;=</code>
                    <code dir="ltr" class="bg-brand-sidebar px-1 rounded">&lt;</code>
                    <code dir="ltr" class="bg-brand-sidebar px-1 rounded">&lt;=</code>
                  </div>
                  <div class="text-brand-text-secondary italic pt-0.5">
                    {i18n.t("topNav.filterExample")}
                  </div>
                </div>
              </div>
            {/if}

            {#if collectionStore.searchQuery.trim() !== ""}
              <div class="mb-3">
                <div
                  class="flex items-center justify-between px-2 py-1 mb-1 border-b border-brand-border/40 select-none"
                >
                  <span class="label-heading text-brand-text-secondary">
                    {i18n.t("topNav.searchSuggestions", {}, "Suggestions")}
                  </span>
                  {#if collectionStore.searchLoading}
                    <span class="text-[10px] text-brand-accent-text font-mono">
                      {i18n.t("topNav.searching", {}, "Searching...")}
                    </span>
                  {/if}
                </div>

                {#if collectionStore.filteredArtists.length === 0 && collectionStore.filteredAlbums.length === 0 && matchingPlaylists.length === 0 && matchingStations.length === 0 && collectionStore.searchResults.length === 0 && collectionStore.folderSearchResults.length === 0 && !collectionStore.searchLoading}
                  <div class="p-3 text-center text-xs text-brand-text-secondary select-none">
                    {i18n.t("topNav.noSuggestions", {}, "No matching suggestions")}
                  </div>
                {:else}
                  <div class="flex flex-col gap-1">
                    {#each collectionStore.filteredArtists.slice(0, MAX_SEARCH_SUGGESTIONS_PER_CATEGORY) as artist (artist.name)}
                      <div
                        role="button"
                        tabindex="0"
                        onclick={() => {
                          if (artist.name) {
                            navigationStore.viewArtist(artist.name);
                            collectionStore.addRecentSearch({
                              kind: "artist",
                              title: artist.name,
                              subtitle: i18n.t("playerBar.artistLabel"),
                              query: artist.name,
                            });
                            isSearchFocused = false;
                          }
                        }}
                        onkeydown={(e) => {
                          if (e.key === "Enter" && artist.name)
                            navigationStore.viewArtist(artist.name);
                          else handleSearchResultKeyDown(e);
                        }}
                        class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                      >
                        <div class="flex items-center gap-3 min-w-0 flex-1">
                          <div
                            class="w-8 h-8 flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border overflow-hidden"
                          >
                            {#if artist.name}
                              {#await collectionStore.getExtendedArtworkForArtist(artist.name)}
                                <User class="w-4 h-4 text-brand-text-secondary" />
                              {:then artwork}
                                {const portraitUrl = $derived(
                                  resolveArtistPortraitUrl(
                                    artwork.artist_portrait_uri,
                                    collectionStore.getArtistProfile(artist.name)
                                      ?.fetched_image_filename,
                                    artist.name,
                                  ),
                                )}
                                {#if portraitUrl}
                                  <img
                                    src={portraitUrl}
                                    crossorigin="anonymous"
                                    alt={artist.name}
                                    class="w-full h-full object-cover"
                                  />
                                {:else}
                                  <User class="w-4 h-4 text-brand-text-secondary" />
                                {/if}
                              {:catch}
                                <User class="w-4 h-4 text-brand-text-secondary" />
                              {/await}
                            {:else}
                              <User class="w-4 h-4 text-brand-text-secondary" />
                            {/if}
                          </div>
                          <div class="flex flex-col min-w-0 flex-1">
                            <span
                              dir="auto"
                              class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                            >
                              {artist.name}
                            </span>
                            <span class="text-xs text-brand-text-secondary truncate">
                              {i18n.t("playerBar.artistLabel")}
                            </span>
                          </div>
                        </div>
                      </div>
                    {/each}

                    {#each collectionStore.filteredAlbums.slice(0, MAX_SEARCH_SUGGESTIONS_PER_CATEGORY) as album (album.album_key || album.album)}
                      <div
                        role="button"
                        tabindex="0"
                        onclick={() => {
                          if (album.album) {
                            navigationStore.viewAlbum(
                              album.album,
                              undefined,
                              album.album_key ?? undefined,
                            );
                            collectionStore.addRecentSearch({
                              kind: "album",
                              title: album.album,
                              subtitle: `${i18n.t("playerBar.albumLabel")} • ${album.artist || i18n.t("collection.unknownArtist")}`,
                              query: album.album,
                              artUrl: album.art_manual || album.art_automatic,
                            });
                            isSearchFocused = false;
                          }
                        }}
                        onkeydown={(e) => {
                          if (e.key === "Enter" && album.album)
                            navigationStore.viewAlbum(
                              album.album,
                              undefined,
                              album.album_key ?? undefined,
                            );
                          else handleSearchResultKeyDown(e);
                        }}
                        class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                      >
                        <div class="flex items-center gap-3 min-w-0 flex-1">
                          <div class="relative shrink-0 overflow-hidden">
                            <CoverArt
                              songId={undefined}
                              artManual={album.art_manual}
                              artAutomatic={album.art_automatic}
                              artEmbedded={album.art_embedded}
                              sizeClass="w-8 h-8"
                            />
                            {#if album.rating === 5}
                              <FavouriteCornerFlag size="xs" />
                            {/if}
                          </div>
                          <div class="flex flex-col min-w-0 flex-1">
                            <span
                              dir="auto"
                              class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                            >
                              {album.album}
                            </span>
                            <span class="text-xs text-brand-text-secondary truncate">
                              {i18n.t("playerBar.albumLabel")} • {album.artist ||
                                i18n.t("collection.unknownArtist")}
                            </span>
                          </div>
                        </div>
                      </div>
                    {/each}

                    {#each matchingPlaylists.slice(0, MAX_SEARCH_SUGGESTIONS_PER_CATEGORY) as item (item.id)}
                      <div
                        role="button"
                        tabindex="0"
                        onclick={() => {
                          if (item.type === "auto") {
                            navigationStore.viewAutoPlaylist(item.ref);
                            collectionStore.addRecentSearch({
                              kind: "playlist",
                              title: item.label,
                              subtitle: item.subtitle,
                              query: item.label,
                            });
                          } else {
                            navigationStore.viewPlaylist(item.id);
                            collectionStore.addRecentSearch({
                              kind: "playlist",
                              title: item.label,
                              subtitle: item.subtitle,
                              query: item.label,
                              entityId: item.id,
                            });
                          }
                          isSearchFocused = false;
                        }}
                        onkeydown={(e) => {
                          if (e.key === "Enter") {
                            if (item.type === "auto") navigationStore.viewAutoPlaylist(item.ref);
                            else navigationStore.viewPlaylist(item.id);
                            isSearchFocused = false;
                          } else {
                            handleSearchResultKeyDown(e);
                          }
                        }}
                        class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                      >
                        <div class="flex items-center gap-3 min-w-0 flex-1">
                          <div
                            class="w-8 h-8 flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden"
                          >
                            <ListMusic class="w-4 h-4 text-brand-text-secondary" />
                          </div>
                          <div class="flex flex-col min-w-0 flex-1">
                            <span
                              dir="auto"
                              class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                            >
                              {item.label}
                            </span>
                            <span class="text-xs text-brand-text-secondary truncate">
                              {item.subtitle}
                            </span>
                          </div>
                        </div>
                      </div>
                    {/each}

                    {#each collectionStore.searchResults.slice(0, MAX_SEARCH_SUGGESTIONS_PER_CATEGORY) as song (song.id)}
                      <div
                        role="button"
                        tabindex="0"
                        onclick={() => {
                          const songTitle = songDisplayTitle(song);
                          if (song.album) {
                            navigationStore.viewAlbum(song.album, song.id);
                          } else {
                            navigationStore.searchLibrary(songTitle);
                          }
                          collectionStore.addRecentSearch({
                            kind: "song",
                            title: songTitle,
                            subtitle: `${i18n.t("playerBar.songLabel")} • ${song.artist || i18n.t("collection.unknownArtist")}`,
                            query: song.album || songTitle,
                            artUrl: song.art_manual || song.art_automatic,
                            entityId: song.id,
                          });
                          isSearchFocused = false;
                        }}
                        onkeydown={(e) => {
                          if (e.key === "Enter") {
                            if (song.album) navigationStore.viewAlbum(song.album, song.id);
                            else navigationStore.searchLibrary(song.title || "");
                            isSearchFocused = false;
                          } else {
                            handleSearchResultKeyDown(e);
                          }
                        }}
                        class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                      >
                        <div class="flex items-center gap-3 min-w-0 flex-1">
                          <CoverArt
                            songId={song.id}
                            artManual={song.art_manual}
                            artAutomatic={song.art_automatic}
                            artEmbedded={song.art_embedded}
                            sizeClass="w-8 h-8"
                          />
                          <div class="flex flex-col min-w-0 flex-1">
                            <span
                              dir="auto"
                              class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                            >
                              {songDisplayTitle(song)}
                            </span>
                            <span class="text-xs text-brand-text-secondary truncate">
                              {i18n.t("playerBar.songLabel")} • {song.artist ||
                                i18n.t("collection.unknownArtist")}
                            </span>
                          </div>
                        </div>
                      </div>
                    {/each}

                    {#each matchingStations as station (station.stationuuid)}
                      <div
                        role="button"
                        tabindex="0"
                        data-testid="search-station-result"
                        onclick={() => openStationResult(station)}
                        onkeydown={(e) => {
                          if (e.key === "Enter") openStationResult(station);
                          else handleSearchResultKeyDown(e);
                        }}
                        class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                      >
                        <div class="flex items-center gap-3 min-w-0 flex-1">
                          <StationFavicon favicon={station.favicon} seed={station.stationuuid} />
                          <div class="flex flex-col min-w-0 flex-1">
                            <span
                              dir="auto"
                              class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                            >
                              {station.name || i18n.t("radio.unnamedStation")}
                            </span>
                            <span class="text-xs text-brand-text-secondary truncate">
                              {stationSubtitle(station)}
                            </span>
                          </div>
                        </div>
                      </div>
                    {/each}
                  </div>

                  {#if collectionStore.folderSearchResults.length > 0}
                    <div class="mt-2 pt-1">
                      <div
                        class="flex items-center justify-between px-2 py-1 mb-1 border-b border-brand-border/40 select-none"
                      >
                        <span class="label-heading text-brand-text-secondary">
                          {i18n.t("topNav.filesAndFolders")}
                        </span>
                      </div>
                      <div class="flex flex-col gap-1">
                        {#each collectionStore.folderSearchResults.slice(0, MAX_SEARCH_SUGGESTIONS_PER_CATEGORY) as folder (`${folder.source.kind}:${folder.source.id}:${folder.path.join("/")}`)}
                          <div
                            role="button"
                            tabindex="0"
                            onclick={() => openSearchedFolder(folder)}
                            onkeydown={(e) => {
                              if (e.key === "Enter") openSearchedFolder(folder);
                              else handleSearchResultKeyDown(e);
                            }}
                            class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                            data-testid="search-folder-result"
                          >
                            <div class="flex items-center gap-3 min-w-0 flex-1">
                              <div
                                class="w-8 h-8 rounded-md flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden"
                              >
                                <FolderIcon class="w-4 h-4 text-brand-text-secondary" />
                              </div>
                              <div class="flex flex-col min-w-0 flex-1">
                                <span
                                  dir="auto"
                                  class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                                >
                                  {folder.name}
                                </span>
                                <span class="text-xs text-brand-text-secondary truncate">
                                  {folder.breadcrumb}
                                </span>
                              </div>
                            </div>
                          </div>
                        {/each}
                      </div>
                    </div>
                  {/if}
                {/if}
              </div>
            {/if}

            <div
              class="flex items-center justify-between px-2 py-1 mb-2 border-b border-brand-border/40 select-none"
            >
              <span class="label-heading text-brand-text-secondary">
                {i18n.t("topNav.recentSearches", {}, "Recent searches")}
              </span>
              {#if collectionStore.recentSearches.length > 0}
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    collectionStore.clearRecentSearches();
                  }}
                  class="text-xs text-brand-text-secondary hover:text-brand-accent-text transition-colors"
                >
                  {i18n.t("topNav.clearRecentSearches", {}, "Clear recent searches")}
                </button>
              {/if}
            </div>

            {#if collectionStore.recentSearches.length === 0}
              <div class="p-4 text-center text-xs text-brand-text-secondary select-none">
                {i18n.t("topNav.noRecentSearches", {}, "No recent searches")}
              </div>
            {:else}
              <div class="flex flex-col gap-1">
                {#each collectionStore.recentSearches as item (item.id)}
                  <div
                    role="button"
                    tabindex="0"
                    onclick={() => selectRecentSearch(item)}
                    onkeydown={(e) => {
                      if (e.key === "Enter") selectRecentSearch(item);
                      else handleSearchResultKeyDown(e);
                    }}
                    class="search-result-item group flex items-center justify-between p-2 rounded-lg hover:bg-brand-main/80 transition-colors focus:outline-none focus:ring-2 focus:ring-brand-accent"
                  >
                    <div class="flex items-center gap-3 min-w-0 flex-1">
                      {#if item.kind === "artist"}
                        {#await collectionStore.getExtendedArtworkForArtist(item.title)}
                          <div
                            class="w-9 h-9 flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden rounded-full"
                          >
                            <User class="w-4 h-4 text-brand-text-secondary" />
                          </div>
                        {:then artwork}
                          {const portraitUrl = $derived(
                            resolveArtistPortraitUrl(
                              artwork.artist_portrait_uri,
                              collectionStore.getArtistProfile(item.title)?.fetched_image_filename,
                              item.title,
                            ),
                          )}
                          {#if portraitUrl}
                            <div
                              class="w-9 h-9 flex-shrink-0 overflow-hidden bg-brand-sidebar border border-brand-border"
                            >
                              <img
                                src={portraitUrl}
                                crossorigin="anonymous"
                                alt={item.title}
                                class="w-full h-full object-cover"
                              />
                            </div>
                          {:else if item.artUrl}
                            <CoverArt
                              songId={typeof item.entityId === "number" ? item.entityId : undefined}
                              artManual={item.artUrl}
                              artAutomatic={item.artUrl}
                              sizeClass="w-9 h-9 rounded-full"
                            />
                          {:else}
                            <div
                              class="w-9 h-9 flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden rounded-full"
                            >
                              <User class="w-4 h-4 text-brand-text-secondary" />
                            </div>
                          {/if}
                        {:catch}
                          <div
                            class="w-9 h-9 flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden rounded-full"
                          >
                            <User class="w-4 h-4 text-brand-text-secondary" />
                          </div>
                        {/await}
                      {:else if item.kind === "station"}
                        <StationFavicon
                          favicon={item.artUrl}
                          seed={String(item.entityId ?? item.title)}
                          sizeClass="w-9 h-9"
                        />
                      {:else if item.artUrl}
                        <CoverArt
                          songId={typeof item.entityId === "number" ? item.entityId : undefined}
                          artManual={item.artUrl}
                          artAutomatic={item.artUrl}
                          sizeClass="w-9 h-9"
                        />
                      {:else}
                        <div
                          class="w-9 h-9 flex-shrink-0 flex items-center justify-center bg-brand-main/60 border border-brand-border/40 overflow-hidden"
                        >
                          {#if item.kind === "album"}
                            <Disc class="w-4 h-4 text-brand-text-secondary" />
                          {:else if item.kind === "playlist"}
                            <ListMusic class="w-4 h-4 text-brand-text-secondary" />
                          {:else if item.kind === "song"}
                            <Music class="w-4 h-4 text-brand-text-secondary" />
                          {:else}
                            <History class="w-4 h-4 text-brand-text-secondary" />
                          {/if}
                        </div>
                      {/if}

                      <div class="flex flex-col min-w-0 flex-1">
                        <span
                          dir="auto"
                          class="text-sm font-medium text-brand-text-primary truncate group-hover:text-brand-accent-text transition-colors"
                        >
                          {item.title}
                        </span>
                        <span class="text-xs text-brand-text-secondary truncate capitalize">
                          {item.subtitle || item.kind}
                        </span>
                      </div>
                    </div>

                    <button
                      type="button"
                      onclick={(e) => {
                        e.stopPropagation();
                        collectionStore.removeRecentSearch(item.id);
                      }}
                      class="p-1.5 opacity-0 group-hover:opacity-100 hover:text-brand-text-primary text-brand-text-secondary transition-all rounded"
                      title={i18n.t("topNav.removeRecentSearchTooltip")}
                    >
                      <X class="w-3.5 h-3.5" />
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          {/if}
        </div>
      {/if}
    </div>

    <!-- Kept outside the search box with a text label: tucked inside as a bare
       icon it read as a search option, not as the way to play loose files. -->
    <Button
      variant="secondary"
      onclick={() => openerStore.openFileDialog()}
      class="shrink-0"
      title={i18n.t("topNav.openFilesTooltip")}
    >
      <FolderOpen class="w-4 h-4" />
      {i18n.t("topNav.open")}
    </Button>
  </div>

  <!-- ms-auto pins the group to the header's inline-end edge instead of letting it
       drift up against the search box. No overflow clipping here: it would cut off
       the buttons' focus rings. -->
  <div class="flex flex-shrink-0 items-center gap-2 ms-auto">
    <!-- Settings and Help stay at every width; back/forward and the logo give way first. -->
    <IconActionButton
      variant="ghost"
      title={settingsLabel}
      aria-current={navigationStore.activeTab === "settings" ? "page" : undefined}
      data-walkthrough-target="library-folders"
      class="relative {CURRENT_PAGE_CLASS}"
      onclick={() => (navigationStore.activeTab = "settings")}
    >
      {#snippet icon()}
        <Settings class="w-5 h-5" />
        {#if hasUpdate}
          <span
            class="absolute top-0.5 end-0.5 p-0.5 rounded-full bg-brand-accent text-brand-accent-contrast flex items-center justify-center"
          >
            <ArrowUp class="w-2.5 h-2.5 stroke-[2.5]" />
          </span>
        {/if}
      {/snippet}
    </IconActionButton>
    <IconActionButton
      variant="ghost"
      title={i18n.t("sidebar.help")}
      aria-current={navigationStore.activeTab === "help" ? "page" : undefined}
      class={CURRENT_PAGE_CLASS}
      onclick={() => (navigationStore.activeTab = "help")}
    >
      {#snippet icon()}<HelpCircle class="w-5 h-5" />{/snippet}
    </IconActionButton>
    <!-- The logo opens Supporting Luminous. -->
    <div class="hidden sm:flex" data-walkthrough-target="support">
      <AppLogo marker />
    </div>
  </div>
</header>

<style>
  /* Nothing ever renders behind this panel but the flat bg-main canvas,
     so it paints the glass result as a solid color instead of running a
     backdrop-filter (see flatGlassColor() in theme.svelte.ts). */
  header.glass-surface {
    position: relative;
    -webkit-backdrop-filter: none !important;
    backdrop-filter: none !important;
    background-color: var(--glass-solid-sidebar) !important;
    border-color: var(--glass-border-color, var(--color-border)) !important;
    box-shadow: var(--glass-highlight, none);
  }

  /* The drop shadow lives here, not on the header: anything that repaints the
     header every frame would re-rasterize the shadow with it, which flickers against
     the song tables' separately composited backdrop-blur layers (#1655). will-change
     gives it a layer header repaints can't invalidate. z-index -1 keeps it above the
     header background but behind its content; the shadow only shows outside the
     border box, i.e. below the header. */
  .header-shadow {
    position: absolute;
    inset: 0;
    z-index: -1;
    pointer-events: none;
    box-shadow: var(--glass-elevation, none);
    will-change: transform;
  }
</style>
