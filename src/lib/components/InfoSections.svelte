<script lang="ts">
  import { displayPath } from "../stores/displayPath.svelte";
  import {
    ArrowSquareOutIcon as ExternalLink,
    ArrowsClockwiseIcon as RefreshCw,
    ArrowSquareOutIcon as OpenInPicard,
    DownloadSimpleIcon as Download,
    FolderIcon as Folder,
    TagIcon as Tag,
  } from "phosphor-svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import type { ContextView } from "../stores/context.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { openBioFile } from "../utils/bioSidecar";
  import { GUIDE_SECTIONS } from "../utils/guideUrl";
  import { openGuide } from "../utils/openGuide";
  import { getAlbumFolderPath, getParentFolder } from "../utils/pathUtils";
  import { openInPicard } from "../utils/picard";
  import { isLiveSong } from "../types";
  import { isRemoteSource } from "../utils/remoteSource";
  import LinkButton from "./LinkButton.svelte";
  import Button from "./Button.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import ArtistInformationPanel from "./ArtistInformationPanel.svelte";
  import ArtistEventsSection from "./ArtistEventsSection.svelte";
  import ArtistDiscoverSection from "./ArtistDiscoverSection.svelte";
  import MarkdownBio from "./MarkdownBio.svelte";
  import SocialIcon from "./SocialIcon.svelte";
  import { tagEditorStore } from "../stores/tagEditor.svelte";

  interface Props {
    /** What to render; see `contextStore.for()`. */
    view: ContextView;
    /** Wording of the empty state: an album/artist has no single track. */
    isEntity?: boolean;
  }

  let { view, isEntity = false }: Props = $props();

  let sections = $derived(view.sections);
  let song = $derived(view.subject?.song);
  let profileArtist = $derived(
    view.subject?.kind === "artist" ? view.subject.name : (view.subject?.song?.artist ?? ""),
  );
  let countryCode = $derived(
    (profileArtist ? collectionStore.getArtistProfile(profileArtist)?.country : null) ||
      (song?.album_artist ? collectionStore.getArtistProfile(song.album_artist)?.country : null),
  );
  let isLive = $derived(song != null && isLiveSong(song));
  let canOpenPicard = $derived(song != null && !isRemoteSource(song) && !isLive);
  let canEditTags = $derived(song != null && !isLive);
  let hasSongMbid = $derived(
    song != null &&
      [
        song.musicbrainz_artist_id,
        song.musicbrainz_album_artist_id,
        song.musicbrainz_release_group_id,
        song.musicbrainz_track_id,
      ].some((id) => !!id?.trim()),
  );

  let folderPath = $derived(
    song?.path ? getAlbumFolderPath([song.path]) || getParentFolder(song.path) : "",
  );

  let displayFolderPath = $derived.by(() => {
    if (!folderPath) return "";
    const shown = displayPath(folderPath);
    const isWindows = shown.includes("\\");
    const sep = isWindows ? "\\" : "/";
    const segments = shown.split(/[\/\\]/).filter(Boolean);
    if (segments.length > 2) {
      return `…${sep}${segments.slice(-2).join(sep)}`;
    }
    return shown;
  });
</script>

<!-- A container, not a viewport query: this sits in the 288px sidebar and in the wide center pane. -->
<div class="@container space-y-6 text-xs">
  {#each sections as section (section.id)}
    {#if section.id === "facts"}
      <ArtistInformationPanel
        sortName={section.context.artist_sort_name}
        gender={section.context.artist_gender}
        beginDate={section.context.artist_begin_date}
        endDate={section.context.artist_end_date}
        ended={section.context.artist_ended}
        artistType={section.context.artist_type}
        beginAreaName={section.context.artist_begin_area_name}
        beginAreaMbid={section.context.artist_begin_area_mbid}
        areaMbid={section.context.artist_area_mbid}
        countryCode={countryCode || section.context.artist_country}
      />
    {:else if section.id === "stationFacts"}
      <div class="space-y-2 text-xs">
        {#if section.country}
          <div class="flex items-start justify-between gap-3">
            <span class="text-brand-text-secondary shrink-0">
              {i18n.t("artistInfo.country", {}, "Country")}
            </span>
            <span class="text-brand-text-primary text-end break-words min-w-0">
              {section.country}
            </span>
          </div>
        {/if}
        {#if section.language}
          <div class="flex items-start justify-between gap-3">
            <span class="text-brand-text-secondary shrink-0">
              {i18n.t("radio.languageFilter", {}, "Language")}
            </span>
            <span class="text-brand-text-primary text-end break-words min-w-0 capitalize">
              {section.language}
            </span>
          </div>
        {/if}
      </div>
    {:else if section.id === "bio"}
      <section class="border border-brand-border/60 rounded-lg bg-brand-sidebar/40 overflow-hidden">
        <div class="flex items-center px-3 py-2 text-xs font-semibold text-brand-text-secondary">
          {#if section.source === "wikipedia"}
            {const wikiLabel = $derived(i18n.t("playerBar.wikipediaSectionLabel", {}, "Wikipedia"))}
            {#if section.wikipediaUrl}
              {const url = $derived(section.wikipediaUrl)}
              <button
                type="button"
                onclick={() => openExternalUrl(url)}
                class="inline-flex items-center gap-1.5 text-brand-text-secondary hover:text-brand-accent-text hover:underline transition-colors cursor-pointer"
                title={wikiLabel}
              >
                <h3>{wikiLabel}</h3>
                <ExternalLink class="w-3 h-3 shrink-0" />
              </button>
            {:else}
              <h3>{wikiLabel}</h3>
            {/if}
          {:else}
            {const targetType = $derived(view.subject?.kind === "album" ? "album" : "artist")}
            {const targetKey = $derived(
              view.subject?.kind === "album" ? view.subject.name : profileArtist,
            )}
            {const filename = $derived(targetType === "album" ? "album.md" : "artist.md")}
            {#if targetKey}
              <button
                type="button"
                onclick={() => void openBioFile(targetType, targetKey, section.text)}
                class="inline-flex items-center gap-1.5 text-brand-text-secondary hover:text-brand-accent-text hover:underline transition-colors cursor-pointer"
                title={i18n.t("markdownEditor.openExternal", {}, "Open in external editor")}
              >
                <h3>{filename}</h3>
                <ExternalLink class="w-3 h-3 shrink-0" />
              </button>
            {:else}
              <h3>{filename}</h3>
            {/if}
          {/if}
        </div>
        <div class="px-3 pb-3 pt-2 border-t border-brand-border/40">
          {#if section.source === "wikipedia"}
            <p class="text-brand-text-secondary leading-relaxed whitespace-pre-line">
              {section.text}
            </p>
          {:else}
            <div class="text-brand-text-secondary leading-relaxed">
              <MarkdownBio text={section.text} disableClamp={true} />
            </div>
          {/if}
        </div>
      </section>
    {:else if section.id === "events"}
      <ArtistEventsSection
        events={section.events}
        loading={section.loading}
        artistName={section.artistName}
        songkickUrl={section.songkickUrl}
        setlistfmUrl={section.setlistfmUrl}
        bandsintownUrl={section.bandsintownUrl}
        musicbrainzUrl={section.musicbrainzUrl}
        onOpenUrl={openExternalUrl}
      />
    {:else if section.id === "links"}
      {#if prefs.discoverEnabled && profileArtist}
        <ArtistDiscoverSection artistName={profileArtist} />
      {/if}
      <div class="grid grid-cols-1 @sm:grid-cols-2 @2xl:grid-cols-3 gap-2.5">
        {#each section.items as item (item.key)}
          <button
            type="button"
            onclick={() => openExternalUrl(item.url)}
            title={item.url}
            class="flex items-center gap-2.5 group/link text-start transition-colors cursor-pointer min-w-0"
          >
            <div
              class="w-7 h-7 rounded-full bg-brand-main/60 {item.isOfficial
                ? 'border-[3px]'
                : 'border'} border-brand-border flex items-center justify-center text-brand-text-secondary group-hover/link:text-brand-accent group-hover/link:border-brand-accent/40 transition-colors shrink-0 shadow-2xs"
            >
              <SocialIcon platform={item.platform} size={14} />
            </div>
            <div class="flex items-center gap-1 min-w-0 flex-1">
              <span class="text-xs font-medium text-brand-text-primary truncate transition-colors">
                {item.label}
              </span>
              <ExternalLink
                class="w-3 h-3 text-brand-text-secondary opacity-0 group-hover/link:opacity-100 transition-opacity shrink-0"
              />
            </div>
          </button>
        {/each}
      </div>
    {/if}
  {/each}

  {#if prefs.discoverEnabled && profileArtist && !sections.some((s) => s.id === "links")}
    <ArtistDiscoverSection artistName={profileArtist} />
  {/if}

  {#if view.loading}
    <div class="flex items-center gap-2 text-brand-text-secondary">
      <RefreshCw class="w-3.5 h-3.5 animate-spin" />
      <span>{i18n.t("playerBar.contextLoading", {}, "Fetching context…")}</span>
    </div>
  {:else if view.error}
    <div class="space-y-2">
      <p class="text-brand-text-secondary">
        {i18n.t(
          "playerBar.contextFetchError",
          {},
          "Couldn't fetch context data. Check your connection and retry.",
        )}
      </p>
      <LinkButton tone="accent" onclick={() => view.refresh()}>
        {i18n.t("playerBar.contextRetry", {}, "Retry")}
      </LinkButton>
    </div>
  {:else if sections.length === 0 && !isLive}
    <div class="space-y-3.5 py-1">
      <div class="space-y-1">
        <h3 class="text-sm font-semibold text-brand-text-primary">
          {isEntity
            ? i18n.t("playerBar.contextEmptyTitleEntity", {}, "No details found yet")
            : i18n.t("playerBar.contextEmptyTitle", {}, "No details for this song yet")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {!isEntity && hasSongMbid
            ? i18n.t(
                "playerBar.contextEmptyDescWithMbid",
                {},
                "No artist bio, facts, or links were found for this song yet.",
              )
            : i18n.t(
                "playerBar.contextEmptyDesc",
                {},
                "Luminous shows what is saved in the song's tags. Fill them in and they appear here.",
              )}
          <LinkButton
            tone="accent"
            inline
            onclick={() => openGuide(GUIDE_SECTIONS.metadataEnrichment)}
            class="font-medium"
          >
            {i18n.t("playerBar.contextLearnEnrichment", {}, "Learn how to get metadata & bios")}
          </LinkButton>
        </p>
      </div>

      <div class="space-y-2">
        <div class="flex flex-col @sm:flex-row gap-2">
          {#if canEditTags && song}
            <Button
              variant="primary"
              size="sm"
              onclick={() => {
                tagEditorStore.open(song.id);
              }}
              class="w-full @sm:flex-1 max-w-xs py-2 shadow-sm"
            >
              <Tag class="w-4 h-4 shrink-0" />
              <span>{i18n.t("playerBar.contextEditTags", {}, "Edit tags")}</span>
            </Button>
          {/if}

          {#if picardStore.available && canOpenPicard && song}
            <Button
              variant="secondary"
              size="sm"
              onclick={() => openInPicard([song.id])}
              class="w-full @sm:flex-1 max-w-xs py-2"
            >
              <OpenInPicard class="w-4 h-4 shrink-0" />
              <span>
                {i18n.t("playerBar.contextOpenFolderInPicard", {}, "Open folder in Picard")}
              </span>
            </Button>
          {:else if !picardStore.available}
            <Button
              variant="secondary"
              size="sm"
              onclick={() => openExternalUrl("https://picard.musicbrainz.org")}
              class="w-full @sm:flex-1 max-w-xs py-2"
            >
              <Download class="w-4 h-4 shrink-0" />
              <span>{i18n.t("playerBar.contextGetPicard", {}, "Get MusicBrainz Picard")}</span>
            </Button>
          {/if}
        </div>

        {#if picardStore.available && canOpenPicard && song && displayFolderPath}
          <div
            class="flex items-center gap-1.5 text-xs text-brand-text-secondary min-w-0"
            title={displayPath(folderPath)}
          >
            <Folder class="w-3.5 h-3.5 shrink-0" />
            <span class="truncate">{displayFolderPath}</span>
          </div>
        {:else if !picardStore.available}
          <p class="text-xs text-brand-text-secondary leading-relaxed">
            {i18n.t("playerBar.contextPicardNotInstalled")}
          </p>
        {:else if picardStore.available && !canOpenPicard}
          <p class="text-xs text-brand-text-secondary leading-relaxed">
            {i18n.t("picard.remoteNotSupportedTooltip")}
          </p>
        {/if}
      </div>
    </div>
  {/if}
</div>
