<script lang="ts">
  import CollectionHeader from "./CollectionHeader.svelte";
  import ViewModeToggle from "./ViewModeToggle.svelte";
  import { TagIcon, GitMergeIcon as GitMerge } from "phosphor-svelte";
  import Plus from "./PlusIcon.svelte";
  import { onMount } from "svelte";
  import { tagsStore } from "../stores/tags.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { prefs, type GenreSortField } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import EmptyState from "./EmptyState.svelte";
  import Select from "./Select.svelte";
  import Button from "./Button.svelte";
  import GenreCards from "./GenreCards.svelte";
  import ArtistTagCards from "./ArtistTagCards.svelte";
  import LanguageCards from "./LanguageCards.svelte";
  import CreateArtistTagGroupDialog from "./CreateArtistTagGroupDialog.svelte";
  import MergeArtistTagDuplicatesDialog from "./MergeArtistTagDuplicatesDialog.svelte";
  import GenreAliasesDialogHost from "./GenreAliasesDialogHost.svelte";

  let showNewGroupDialog = $state(false);
  let showDuplicatesDialog = $state(false);

  async function handleMergeDuplicates(into: string, spellings: string[]) {
    const count = await tagsStore.mergeArtistTagSpellings(into, spellings);
    toastStore.show(
      i18n.t(
        "songTags.duplicatesMergedToast",
        { count, name: into },
        `Merged into "${into}" (${count} artists updated)`,
      ),
      "success",
    );
  }

  let genreNames = $derived(new Set(tagsStore.allTags.map((t) => t.name.toLowerCase())));

  let artistOnlyHierarchy = $derived.by(() => {
    return tagsStore.artistHierarchy
      .filter((g) => !genreNames.has(g.name.toLowerCase()))
      .map((g) => ({
        ...g,
        children: g.children.filter((c) => !genreNames.has(c.name.toLowerCase())),
      }));
  });

  let totalArtistTagCount = $derived.by(() => {
    const names = new Set<string>();
    for (const g of artistOnlyHierarchy) {
      names.add(g.name.toLowerCase());
      for (const c of g.children) {
        names.add(c.name.toLowerCase());
      }
    }
    return names.size;
  });

  async function handleCreateGroup(groupName: string, tagsToReparent: string[]) {
    showNewGroupDialog = false;
    await tagsStore.createArtistTagGroup(groupName);
    for (const tag of tagsToReparent) {
      await tagsStore.reparentArtistTag(tag, groupName);
    }
    if (tagsToReparent.length > 0) {
      toastStore.show(
        i18n.t(
          "songTags.groupToast",
          { count: tagsToReparent.length, name: groupName },
          `Grouped ${tagsToReparent.length} tags under "${groupName}"`,
        ),
        "success",
      );
    }
  }

  // This view mounts/unmounts with the tab (not a persistent singleton like
  // collectionStore), so the listener must be torn down on unmount — an
  // uncleaned Tauri listen() here would leak and re-fire once per every past
  // visit to this tab, compounding on itself.
  onMount(() => {
    let unlistenHierarchy: (() => void) | undefined;
    let unlistenArtistHierarchy: (() => void) | undefined;
    tagsStore.listenForHierarchyChanges().then((fn) => {
      unlistenHierarchy = fn;
    });
    tagsStore.listenForArtistHierarchyChanges().then((fn) => {
      unlistenArtistHierarchy = fn;
    });
    tagsStore.loadHierarchy().catch((e) => console.error("Failed to load tag hierarchy:", e));
    tagsStore.loadArtistTags().catch((e) => console.error("Failed to load artist tags:", e));
    tagsStore
      .loadArtistTagDuplicates()
      .catch((e) => console.error("Failed to load artist tag duplicates:", e));
    tagsStore
      .loadArtistHierarchy()
      .catch((e) => console.error("Failed to load artist tag hierarchy:", e));
    tagsStore.loadLanguages().catch((e) => console.error("Failed to load languages:", e));
    return () => {
      unlistenHierarchy?.();
      unlistenArtistHierarchy?.();
    };
  });

  /** Language card click. */
  function openLanguage(code: string) {
    navigationStore.viewLanguage(code);
  }

  /** Artist tag card click. */
  function openArtistTag(tagName: string) {
    navigationStore.viewArtistTag(tagName);
  }

  // Every card/chip click routes straight through to AutoPlaylistDetailView
  // (#548). A top-level card and a sub-genre chip resolve to the exact same
  // curated-tag auto-playlist lookup (navigationStore.viewGenreTag); dragging
  // a chip between cards only moves curation metadata.

  /** Root-level card click. */
  function openMainTag(tagName: string) {
    navigationStore.viewGenreTag(tagName);
  }

  /** Sub-genre chip click. */
  function openGenreEdge(_rootTag: string, childTag: string) {
    navigationStore.viewGenreTag(childTag);
  }

  /** Songs with no genre value at all. */
  function openNoGenre() {
    navigationStore.viewAutoPlaylist({ kind: "no_genre" });
  }
</script>

<div class="flex-1 overflow-y-auto scroll-layer pb-dock">
  <CollectionHeader
    title={i18n.t("sidebar.genres")}
    subtitle={i18n.plural("collection.genreCount", tagsStore.allTags.length)}
  >
    {#snippet actions()}
      <!-- Cards / rows toggle -->
      <ViewModeToggle
        mode={prefs.genreCardsViewMode}
        onchange={(m) => prefs.setGenreCardsViewMode(m)}
      />
      <!-- Sort dropdown -->
      <div class="relative">
        <Select
          value={`${prefs.genreSortField}-${prefs.genreSortAsc}`}
          onchange={(e) => {
            const [field, asc] = e.currentTarget.value.split("-");
            prefs.setGenreSortField(field as GenreSortField);
            prefs.setGenreSortAsc(asc === "true");
          }}
          class="bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-brand-text-secondary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
        >
          <option value="name-true">▲ {i18n.t("songTags.sortName", {}, "Name")}</option>
          <option value="name-false">▼ {i18n.t("songTags.sortName", {}, "Name")}</option>
          <option value="count-true">▲ {i18n.t("songTags.sortSongCount", {}, "Song count")}</option>
          <option value="count-false">
            ▼ {i18n.t("songTags.sortSongCount", {}, "Song count")}
          </option>
        </Select>
      </div>
    {/snippet}

    {#snippet toolbar()}
      {#if totalArtistTagCount > 0}
        <Button
          onclick={() => {
            showNewGroupDialog = true;
          }}
          variant="primary"
          title={i18n.t("songTags.newArtistGroup", {}, "New group…")}
        >
          <Plus class="w-4 h-4" />
          <span>{i18n.t("songTags.newArtistGroup", {}, "New group…")}</span>
        </Button>
      {/if}
      <Button
        onclick={() => tagsStore.openAliasDialog()}
        variant="secondary"
        title={i18n.t("songTags.manageAliases", {}, "Manage aliases…")}
      >
        <span>{i18n.t("songTags.manageAliases", {}, "Manage aliases…")}</span>
      </Button>
    {/snippet}
  </CollectionHeader>

  <div class="px-6">
    {#if totalArtistTagCount > 0}
      <div class="mb-6">
        <h2 class="text-xl font-semibold text-brand-text-primary mb-2.5">
          {i18n.t("songTags.artistTagsHeading", {}, "Artist tags")}
        </h2>
        {#if tagsStore.artistTagDuplicates.length > 0}
          <div
            class="mb-3 flex items-center gap-3 rounded-lg bg-brand-sidebar border border-brand-border px-3 py-2"
            data-testid="artist-tag-duplicates-banner"
          >
            <GitMerge class="w-4 h-4 shrink-0 text-brand-accent-text" />
            <span class="flex-1 min-w-0 text-sm text-brand-text-primary">
              {i18n.plural("songTags.duplicatesBanner", tagsStore.artistTagDuplicates.length)}
            </span>
            <Button variant="secondary" size="sm" onclick={() => (showDuplicatesDialog = true)}>
              {i18n.t("songTags.duplicatesReview", {}, "Review…")}
            </Button>
          </div>
        {/if}
        <ArtistTagCards
          hierarchy={artistOnlyHierarchy}
          onOpenTag={openArtistTag}
          sortField={prefs.genreSortField}
          sortAsc={prefs.genreSortAsc}
          compact={prefs.genreCardsViewMode === "rows"}
          minimal={prefs.genreCardsViewMode === "compact"}
        />
      </div>
    {/if}

    {#if tagsStore.languages.length > 0}
      <div class="mb-6">
        <h2 class="text-xl font-semibold text-brand-text-primary mb-2.5">
          {i18n.t("collection.languages", {}, "Languages")}
        </h2>
        <LanguageCards
          onOpenLanguage={openLanguage}
          sortField={prefs.genreSortField}
          sortAsc={prefs.genreSortAsc}
          compact={prefs.genreCardsViewMode === "rows"}
          minimal={prefs.genreCardsViewMode === "compact"}
        />
      </div>
    {/if}

    {#if tagsStore.allTags.length === 0 && tagsStore.noGenreCount === 0 && tagsStore.artistTags.length === 0 && tagsStore.languages.length === 0}
      <div class="py-16">
        <EmptyState
          icon={TagIcon}
          title={i18n.t("songTags.emptyTitle", {}, "No tags yet")}
          subtitle={i18n.t(
            "songTags.emptySubtitle",
            {},
            "Right-click a song and choose edit tags to give it a genre — the first value is its main category, the rest are subgenres.",
          )}
        />
      </div>
    {:else}
      <h2 class="text-xl font-semibold text-brand-text-primary mb-3">
        {i18n.t("songTags.songTagsHeading", {}, "Song tags")}
      </h2>
      <GenreCards
        onOpenMainTag={openMainTag}
        onOpenGenreEdge={openGenreEdge}
        sortField={prefs.genreSortField}
        sortAsc={prefs.genreSortAsc}
        compact={prefs.genreCardsViewMode === "rows"}
        minimal={prefs.genreCardsViewMode === "compact"}
        noGenreCount={tagsStore.noGenreCount}
        onOpenNoGenre={openNoGenre}
      />
    {/if}
  </div>
</div>

{#if showNewGroupDialog}
  <CreateArtistTagGroupDialog
    onConfirm={(name) => handleCreateGroup(name, [])}
    onCancel={() => {
      showNewGroupDialog = false;
    }}
  />
{/if}

{#if showDuplicatesDialog}
  <MergeArtistTagDuplicatesDialog
    groups={tagsStore.artistTagDuplicates}
    onMerge={handleMergeDuplicates}
    onClose={() => {
      showDuplicatesDialog = false;
    }}
  />
{/if}

<GenreAliasesDialogHost />
