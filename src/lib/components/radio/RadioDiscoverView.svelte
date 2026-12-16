<script lang="ts">
  import { onMount } from "svelte";
  import { MagnifyingGlassIcon as Search, BroadcastIcon as Broadcast } from "phosphor-svelte";
  import X from "../XIcon.svelte";
  import { radioStore } from "../../stores/radio.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import type { RadioDirectoryOrder } from "../../types";
  import Input from "../Input.svelte";
  import Select from "../Select.svelte";
  import Button from "../Button.svelte";
  import { radioCountryName, radioLanguageName } from "../../utils/radioNames";
  import RadioTable, { type RadioTableRow } from "./RadioTable.svelte";

  const MIN_BITRATE_OPTIONS = [64, 128, 192, 256, 320];
  const DISCOVER_SORTABLE_FIELDS = new Set(["name", "clickcount", "votes", "bitrate"]);

  let scrollContainerEl: HTMLElement | null = $state(null);

  const tableRows = $derived<RadioTableRow[]>(
    radioStore.discoverStations.map((station) => ({
      key: station.stationuuid,
      station,
    })),
  );

  const hasActiveFilters = $derived(
    Boolean(
      radioStore.searchQuery.trim() ||
      radioStore.selectedCountry ||
      radioStore.selectedLanguage ||
      radioStore.selectedCodec ||
      radioStore.selectedHls !== null ||
      radioStore.selectedMinBitrate,
    ),
  );

  onMount(() => {
    const savedScroll = radioStore.getScrollTop("discover");
    if (scrollContainerEl && savedScroll > 0) {
      scrollContainerEl.scrollTop = savedScroll;
    }
  });
</script>

<div class="@container flex flex-col h-full min-h-0 gap-3" data-testid="radio-discover-view">
  <!-- Search & filter bar -->
  <div class="flex flex-wrap items-center gap-2 shrink-0">
    <Input
      type="text"
      size="sm"
      surface="sidebar"
      data-testid="radio-search-input"
      value={radioStore.searchQuery}
      oninput={(e) => radioStore.setSearchQuery(e.currentTarget.value)}
      placeholder={i18n.t("radio.searchPlaceholder")}
      class="flex-1 min-w-[12rem]"
    >
      {#snippet leading()}
        <Search class="w-4 h-4" />
      {/snippet}
      {#snippet trailing()}
        {#if radioStore.searchQuery}
          <button
            type="button"
            onclick={() => radioStore.setSearchQuery("", true)}
            aria-label={i18n.t("radio.clearSearch")}
            class="w-6 h-6 inline-flex items-center justify-center rounded-full text-brand-text-secondary hover:text-brand-text-primary transition-colors"
          >
            <X class="w-3.5 h-3.5" />
          </button>
        {/if}
      {/snippet}
    </Input>

    <Select
      ariaLabel={i18n.t("radio.sortBy")}
      value={radioStore.orderBy}
      onchange={(e) => {
        radioStore.orderBy = e.currentTarget.value as RadioDirectoryOrder;
      }}
      class="ps-2.5 pe-8 py-1.5 rounded-lg bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-xs text-brand-text-primary focus:outline-none focus:border-brand-accent"
    >
      <option value="clickcount">{i18n.t("radio.sortPopularity")}</option>
      <option value="votes">{i18n.t("radio.sortVotes")}</option>
      <option value="name">{i18n.t("radio.sortName")}</option>
      <option value="bitrate">{i18n.t("radio.sortBitrate")}</option>
    </Select>

    <Select
      ariaLabel={i18n.t("radio.filterCountry")}
      value={radioStore.selectedCountry ?? ""}
      onchange={(e) => radioStore.setFilter("country", e.currentTarget.value || null)}
      class="ps-2.5 pe-8 py-1.5 rounded-lg bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-xs text-brand-text-primary max-w-[11rem] focus:outline-none focus:border-brand-accent"
    >
      <option value="">{i18n.t("radio.allCountries")}</option>
      {#each radioStore.facets.countries as c (c.code ?? c.name)}
        <option value={c.code ?? c.name}>
          {radioCountryName(c.code, c.name, i18n.currentLocale)} ({c.stationcount})
        </option>
      {/each}
    </Select>

    <Select
      ariaLabel={i18n.t("radio.filterLanguage")}
      value={radioStore.selectedLanguage ?? ""}
      onchange={(e) => radioStore.setFilter("language", e.currentTarget.value || null)}
      class="hidden @md:block ps-2.5 pe-8 py-1.5 rounded-lg bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-xs text-brand-text-primary max-w-[10rem] focus:outline-none focus:border-brand-accent"
    >
      <option value="">{i18n.t("radio.allLanguages")}</option>
      {#each radioStore.facets.languages as lang (lang.name)}
        <option value={lang.name}>
          {radioLanguageName(lang.name, i18n.currentLocale)} ({lang.stationcount})
        </option>
      {/each}
    </Select>

    <Select
      ariaLabel={i18n.t("radio.filterCodec")}
      value={radioStore.selectedCodec ?? (radioStore.hideUnsupported ? "" : "__all__")}
      onchange={(e) => {
        const val = e.currentTarget.value;
        if (val === "__all__") {
          radioStore.setCodecFilter(null, false);
        } else if (val === "") {
          radioStore.setCodecFilter(null, true);
        } else {
          radioStore.setCodecFilter(val, radioStore.hideUnsupported);
        }
      }}
      class="ps-2.5 pe-8 py-1.5 rounded-lg bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-xs text-brand-text-primary max-w-[12rem] focus:outline-none focus:border-brand-accent"
    >
      <option value="">{i18n.t("radio.allCodecs")}</option>
      <option value="__all__">{i18n.t("radio.includeUnsupportedCodecs")}</option>
      {#each radioStore.facets.codecs as codec (codec.name)}
        <option value={codec.name}>
          {codec.name} ({codec.stationcount})
        </option>
      {/each}
    </Select>

    <Select
      ariaLabel={i18n.t("radio.filterHls")}
      value={radioStore.selectedHls === true ? "1" : radioStore.selectedHls === false ? "0" : ""}
      onchange={(e) => {
        const val = e.currentTarget.value;
        radioStore.setHlsFilter(val === "1" ? true : val === "0" ? false : null);
      }}
      class="hidden @md:block ps-2.5 pe-8 py-1.5 rounded-lg bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-xs text-brand-text-primary max-w-[9rem] focus:outline-none focus:border-brand-accent"
    >
      <option value="">{i18n.t("radio.anyHls")}</option>
      <option value="0">{i18n.t("radio.excludeHls")}</option>
      <option value="1">{i18n.t("radio.hlsOnly")}</option>
    </Select>

    <Select
      ariaLabel={i18n.t("radio.filterMinBitrate")}
      value={String(radioStore.selectedMinBitrate ?? "")}
      onchange={(e) => radioStore.setMinBitrate(Number(e.currentTarget.value) || null)}
      class="hidden @lg:block ps-2.5 pe-8 py-1.5 rounded-lg bg-brand-sidebar border border-brand-border hover:border-brand-accent/60 text-xs text-brand-text-primary max-w-[10rem] focus:outline-none focus:border-brand-accent"
    >
      <option value="">{i18n.t("radio.anyBitrate")}</option>
      {#each MIN_BITRATE_OPTIONS as kbps (kbps)}
        <option value={String(kbps)}>{i18n.t("radio.minBitrateOption", { kbps })}</option>
      {/each}
    </Select>

    {#if hasActiveFilters}
      <Button
        variant="ghost"
        size="sm"
        onclick={() => radioStore.clearFilters()}
        class="text-brand-accent-text hover:text-brand-accent-text hover:bg-brand-accent/10"
      >
        {i18n.t("radio.clearFilters")}
      </Button>
    {/if}
  </div>

  <!-- Station results -->
  {#snippet discoverEmpty()}
    <div data-testid="radio-discover-empty" class="space-y-3 text-brand-text-secondary">
      <Broadcast class="w-8 h-8 mx-auto opacity-50" />
      <p class="text-sm">{i18n.t("radio.noStationsMatch")}</p>
      {#if hasActiveFilters}
        <Button
          variant="accent-soft"
          size="sm"
          onclick={() => radioStore.clearFilters()}
          class="mx-auto"
        >
          {i18n.t("radio.clearFilters")}
        </Button>
      {/if}
    </div>
  {/snippet}

  <div
    bind:this={scrollContainerEl}
    onscroll={(e) => radioStore.setScrollTop("discover", e.currentTarget.scrollTop)}
    class="flex-1 min-h-0 overflow-x-hidden overflow-y-auto scroll-layer border border-brand-border/60 rounded-xl acrylic-chrome relative"
  >
    <RadioTable
      rows={tableRows}
      mode="discover"
      sortField={radioStore.orderBy}
      sortAsc={radioStore.orderBy === "name"}
      sortableColumns={DISCOVER_SORTABLE_FIELDS}
      onToggleSort={(field) => {
        if (DISCOVER_SORTABLE_FIELDS.has(field)) {
          radioStore.orderBy = field as RadioDirectoryOrder;
        }
      }}
      loading={radioStore.discoverLoading && radioStore.discoverStations.length === 0}
      emptyState={discoverEmpty}
      onRowDoubleClick={(row) => void radioStore.playStation(row.station)}
      onToggleSave={(s) => void radioStore.toggleSaveStation(s)}
      onTagClick={(tag) => radioStore.setSearchQuery(tag, true)}
    />
  </div>
</div>
