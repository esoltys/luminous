<script lang="ts">
  import { sameAlbum } from "$lib/utils/albumKey";
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    CopySimpleIcon as Copy,
    DownloadSimpleIcon as Download,
    SunIcon as Sun,
    MoonIcon as Moon,
    DiceFiveIcon as DiceFive,
  } from "phosphor-svelte";
  import { clampLyricsExcerpt, extendLyricsExcerpt } from "../utils/lyricsShare";
  import X from "./XIcon.svelte";
  import Plus from "./PlusIcon.svelte";
  import Minus from "./MinusIcon.svelte";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import Toggle from "./Toggle.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { formatHoursMinutes } from "../utils/formatters";
  import { formatAlbumYear } from "../utils/albumYear";
  import { toastStore } from "../stores/toast.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { extractColorsFromImage, themeStore } from "../stores/theme.svelte";
  import { playerStore } from "../stores/player.svelte";
  import {
    getCoverArtUrl,
    isLiveSong,
    resolveArtUrl,
    type PlaylistKind,
    type Song,
    type StatsSummary,
    type StatsRange,
    type StatsTopItem,
  } from "../types";
  import { getArtistAlbums, classifyRelease } from "../utils/artist";
  import { formatPlaylistItemCount } from "../utils/playlist";
  import { statsBarPercents } from "../utils/statsBars";
  import {
    songsToCoverStack,
    getArtistCoverStack,
    resolveArtistPortraitUrl,
    resolveArtistLogoUrl,
    type CoverStackItem,
  } from "../utils/covers";
  import { bucketListeningClock } from "../utils/listeningClock";
  import type { DaypartBucket } from "../utils/daypart";
  import {
    SHARE_ASPECT_RATIOS,
    rasterizeShareCard,
    rasterizeStatsShareCard,
    rasterizeLyricsShareCard,
    toDataUri,
    MOSAIC_FIT_MAX_COVERS,
    blobToBase64,
    type ShareAspectRatio,
    type ShareCardTheme,
    type ShareCardTrack,
    type ShareCover,
    type StatsShareCardSection,
    type StatsShareCardClockBucket,
  } from "../utils/shareCard";

  export type ShareEntity =
    | { kind: "album"; albumName: string }
    // `playlistKind` words the count ("6 stations" for a station list).
    | { kind: "playlist"; title: string; songs: Song[]; playlistKind?: PlaylistKind }
    | { kind: "artist"; artistName: string }
    | { kind: "stats"; summary: StatsSummary; range: StatsRange; rangeLabel: string }
    // A single Top N category shared on its own (e.g. just "Top Songs"),
    // separate from the full 4-category "stats" summary — reuses the
    // entity-card engine's numbered track list rather than the stats grid,
    // since a single ranked list is exactly what that already renders.
    | {
        kind: "stats-section";
        sectionTitle: string;
        sectionKind: "artist" | "album" | "song" | "genre";
        rangeLabel: string;
        items: StatsTopItem[];
      }
    // A few lines of a song's lyrics. `lines` and `startIndex` are a snapshot
    // from `shareableLyrics()` taken when the dialog opens, so the dialog never
    // re-fetches lyrics and a track change while it's open doesn't swap them.
    | { kind: "lyrics"; song: Song; lines: string[]; startIndex: number };

  let { entity, onClose }: { entity: ShareEntity; onClose: () => void } = $props();

  // Remembered across cards/sessions as app settings — a user who picks
  // 9:16 + track list once almost always wants the same setup next time.
  const SETTING_ASPECT_RATIO = "share_card_aspect_ratio";
  const SETTING_THEME = "share_card_theme";
  const SETTING_INCLUDE_TRACK_LIST = "share_card_include_track_list";
  const SETTING_INCLUDE_LIBRARY_INFO = "share_card_include_library_info";
  const SETTING_INCLUDE_BARS = "share_card_include_bars";
  const SETTING_INCLUDE_TIME_OF_DAY = "share_card_include_time_of_day";
  const SETTING_USE_LOGO = "share_card_use_logo";
  const SETTING_LYRIC_LINES = "share_card_lyric_lines";

  let aspectRatio = $state<ShareAspectRatio>("1:1");
  let theme = $state<ShareCardTheme>("dark");
  let includeTrackList = $state(true);
  let includeLibraryInfo = $state(true);
  let includeBars = $state(true);
  let includeTimeOfDay = $state(true);
  let useLogo = $state(true);
  let lyricLineCount = $state(2);
  let settingsLoaded = $state(false);
  let previewUrl = $state<string | null>(null);
  let rendering = $state(false);
  let exporting = $state(false);
  let lastBlob: Blob | null = null;

  onMount(async () => {
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      const savedRatio = settings[SETTING_ASPECT_RATIO];
      if (savedRatio && SHARE_ASPECT_RATIOS.some((r) => r.id === savedRatio)) {
        aspectRatio = savedRatio as ShareAspectRatio;
      }
      const savedTheme = settings[SETTING_THEME];
      if (savedTheme === "light" || savedTheme === "dark") {
        theme = savedTheme;
      }
      const savedTrackList = settings[SETTING_INCLUDE_TRACK_LIST];
      if (savedTrackList === "true" || savedTrackList === "false") {
        includeTrackList = savedTrackList === "true";
      }
      const savedLibraryInfo = settings[SETTING_INCLUDE_LIBRARY_INFO];
      if (savedLibraryInfo === "true" || savedLibraryInfo === "false") {
        includeLibraryInfo = savedLibraryInfo === "true";
      }
      const savedBars = settings[SETTING_INCLUDE_BARS];
      if (savedBars === "true" || savedBars === "false") {
        includeBars = savedBars === "true";
      }
      const savedTimeOfDay = settings[SETTING_INCLUDE_TIME_OF_DAY];
      if (savedTimeOfDay === "true" || savedTimeOfDay === "false") {
        includeTimeOfDay = savedTimeOfDay === "true";
      }
      if (settings[SETTING_USE_LOGO] === "true" || settings[SETTING_USE_LOGO] === "false") {
        useLogo = settings[SETTING_USE_LOGO] === "true";
      }
      const savedLyricLines = Number(settings[SETTING_LYRIC_LINES]);
      // Taken as is: lyricExcerpt clamps it to the cap and to the song.
      if (Number.isInteger(savedLyricLines)) lyricLineCount = savedLyricLines;
    } catch (err) {
      console.error("Failed to load share card settings:", err);
    } finally {
      settingsLoaded = true;
    }
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", { key: SETTING_ASPECT_RATIO, value: aspectRatio });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", { key: SETTING_THEME, value: theme });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", {
      key: SETTING_INCLUDE_TRACK_LIST,
      value: String(includeTrackList),
    });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", {
      key: SETTING_INCLUDE_LIBRARY_INFO,
      value: String(includeLibraryInfo),
    });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", { key: SETTING_INCLUDE_BARS, value: String(includeBars) });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", {
      key: SETTING_INCLUDE_TIME_OF_DAY,
      value: String(includeTimeOfDay),
    });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", { key: SETTING_USE_LOGO, value: String(useLogo) });
  });

  $effect(() => {
    if (!settingsLoaded) return;
    void invoke("set_app_setting", { key: SETTING_LYRIC_LINES, value: String(lyricLineCount) });
  });

  // ---- Lyrics card: which lines are quoted ----

  let lyricLines = $derived(entity.kind === "lyrics" ? entity.lines : []);
  // Not persisted: it's per song, and the dialog opens on the line being sung.
  let lyricStart = $state(untrack(() => (entity.kind === "lyrics" ? entity.startIndex : 0)));
  let lyricExcerpt = $derived(clampLyricsExcerpt(lyricLines.length, lyricStart, lyricLineCount));
  let lyricExcerptLines = $derived(
    lyricLines.slice(lyricExcerpt.start, lyricExcerpt.start + lyricExcerpt.count),
  );

  /** Click starts the excerpt at `index`; Shift-click stretches it from its current start to `index`. */
  function pickLyricLine(index: number, extend: boolean) {
    if (extend) {
      ({ start: lyricStart, count: lyricLineCount } = extendLyricsExcerpt(
        lyricLines.length,
        lyricExcerpt.start,
        index,
      ));
    } else {
      lyricStart = index;
    }
  }

  /** Whether the stepper can add a line: false at the cap or once the song runs out. */
  let canAddLyricLine = $derived(
    clampLyricsExcerpt(lyricLines.length, 0, lyricExcerpt.count + 1).count > lyricExcerpt.count,
  );

  /**
   * Centres the picker on its first selected line when the dialog opens. Sets the list's own
   * scrollTop (the list is the lines' offsetParent) rather than scrollIntoView, which would
   * also scroll the dialog, and waits a frame because the list has no layout yet at mount.
   */
  function scrollToExcerpt(list: HTMLElement) {
    requestAnimationFrame(() => {
      const line = list.querySelector<HTMLElement>(`[data-line="${lyricExcerpt.start}"]`);
      if (line) list.scrollTop = line.offsetTop - (list.clientHeight - line.offsetHeight) / 2;
    });
  }

  // Only the album/playlist entity cards have a track list to toggle —
  // artist and stats cards never show one, and a stats-section card's list
  // *is* the whole card, so it's always shown with no toggle to hide it.
  let showTrackListToggle = $derived(entity.kind === "album" || entity.kind === "playlist");
  let effectiveIncludeTrackList = $derived(
    entity.kind === "stats-section" ? true : showTrackListToggle && includeTrackList,
  );
  // The artist/playlist cards' metadata line (album/track counts, duration)
  // is "library data" that can be toggled off for users who just want a
  // clean name-and-image card — independent of the playlist card's own
  // track-list toggle.
  let showLibraryToggle = $derived(entity.kind === "artist" || entity.kind === "playlist");
  // Only the ranked stats cards have proportional bars to hide (#1475).
  let showBarsToggle = $derived(entity.kind === "stats" || entity.kind === "stats-section");
  let showTimeOfDayToggle = $derived(entity.kind === "stats");

  let albumItem = $derived(
    entity.kind === "album"
      ? collectionStore.albums.find((a) => sameAlbum(a.album, entity.albumName)) || null
      : null,
  );
  let albumSongs = $state<Song[]>([]);

  $effect(() => {
    if (entity.kind !== "album") {
      albumSongs = [];
      return;
    }
    const name = entity.albumName;
    let cancelled = false;
    invoke<Song[]>("get_songs_by_album", { album: name })
      .then((fetched) => {
        if (!cancelled) albumSongs = fetched;
      })
      .catch((err) => console.error("Failed to load songs for share card:", err));
    return () => {
      cancelled = true;
    };
  });

  let artistSongs = $state<Song[]>([]);
  let artistPortraitUrl = $state<string | null>(null);
  // The artist's band logo, as a data URI once it has loaded (null when there isn't one).
  let artistLogoDataUri = $state<string | null>(null);
  // Offered only when this artist has a logo that loaded; the card falls back to the name otherwise.
  let showLogoToggle = $derived(entity.kind === "artist" && !!artistLogoDataUri);
  let titleLogoDataUri = $derived(showLogoToggle && useLogo ? artistLogoDataUri : null);

  $effect(() => {
    if (entity.kind !== "artist") {
      artistSongs = [];
      artistPortraitUrl = null;
      artistLogoDataUri = null;
      return;
    }
    const name = entity.artistName;
    let cancelled = false;
    invoke<Song[]>("get_songs_by_artist", { artist: name })
      .then((fetched) => {
        if (!cancelled) artistSongs = fetched;
      })
      .catch((err) => console.error("Failed to load songs for share card:", err));
    collectionStore.getExtendedArtworkForArtist(name).then((res) => {
      if (!cancelled) {
        artistPortraitUrl = resolveArtistPortraitUrl(
          res?.artist_portrait_uri,
          collectionStore.getArtistProfile(name)?.fetched_image_filename,
        );
      }
      const logoUrl = resolveArtistLogoUrl(
        res?.band_logo_uri,
        collectionStore.getArtistProfile(name)?.fetched_logo_filename,
      );
      if (!logoUrl) {
        if (!cancelled) artistLogoDataUri = null;
        return;
      }
      void toDataUri(logoUrl).then((uri) => {
        if (!cancelled) artistLogoDataUri = uri;
      });
    });
    return () => {
      cancelled = true;
    };
  });

  let artistAlbums = $derived(
    entity.kind === "artist" ? getArtistAlbums(collectionStore.albums, entity.artistName) : [],
  );
  // "Album count" means full albums, matching ArtistDetailView's fullAlbums
  // split — EPs and singles are real releases but users reported the raw
  // artistAlbums.length (which includes them) reading as an inflated,
  // confusing "album count" on the card.
  let artistFullAlbumCount = $derived(
    artistAlbums.filter((a) => classifyRelease(a.track_count, a.total_duration_nanosec) === "album")
      .length,
  );

  // Songs backing the entity-card path (album/playlist/artist) — the stats
  // card has no song list of its own.
  let songs = $derived.by((): Song[] => {
    if (entity.kind === "album") return albumSongs;
    if (entity.kind === "playlist") return entity.songs;
    if (entity.kind === "artist") return artistSongs;
    return [];
  });

  let sortedTracks = $derived.by(() => {
    if (entity.kind !== "album") return songs;
    return [...songs].sort((a, b) => {
      if ((a.disc ?? 1) !== (b.disc ?? 1)) return (a.disc ?? 1) - (b.disc ?? 1);
      return (a.track ?? 0) - (b.track ?? 0);
    });
  });

  /** Pairs each ranked item with its proportional-bar percent (#1475), shared with the Stats lists. */
  function withBarPercents(items: StatsTopItem[]) {
    const percents = statsBarPercents(items);
    return items.map((it, i) => ({ ...it, percent: percents[i] }));
  }

  let trackCards = $derived<ShareCardTrack[]>(
    entity.kind === "stats-section"
      ? withBarPercents(entity.items.slice(0, 10)).map((it, i) => ({
          number: i + 1,
          title: it.label,
          secondary: it.secondary,
          percent: includeBars ? it.percent : null,
        }))
      : entity.kind === "playlist"
        ? // A playlist spans multiple artists, unlike an album, so each row
          // needs its own artist to be legible on its own.
          sortedTracks.map((s, i) => ({
            number: i + 1,
            title: s.title || "",
            secondary: s.artist || s.album_artist || "",
          }))
        : sortedTracks.map((s) => ({ number: s.track ?? null, title: s.title || "" })),
  );

  let totalDurationLabel = $derived.by(() => {
    const totalNs = songs.reduce(
      (sum, s) => sum + (isLiveSong(s) ? 0 : (s.length_nanosec ?? 0)),
      0,
    );
    if (totalNs <= 0) return "";
    return formatHoursMinutes(Math.round(totalNs / 1_000_000_000 / 60));
  });

  let cardTitle = $derived.by(() => {
    switch (entity.kind) {
      case "album":
        return entity.albumName || i18n.t("collection.unknownAlbum");
      case "playlist":
        return entity.title || i18n.t("playlists.untitledPlaylistName");
      case "artist":
        return entity.artistName || i18n.t("collection.unknownArtist");
      case "stats":
        return entity.rangeLabel;
      case "stats-section":
        return entity.sectionTitle;
      case "lyrics":
        return entity.song.title || i18n.t("collection.unknownSong");
    }
  });

  let cardSubtitle = $derived.by(() => {
    if (entity.kind === "lyrics") {
      return entity.song.artist || entity.song.album_artist || i18n.t("collection.unknownArtist");
    }
    if (entity.kind !== "album") return "";
    if (albumItem?.artist) return albumItem.artist;
    if (songs.length > 0) return songs[0].album_artist || songs[0].artist || "";
    return "";
  });

  let cardMetadataLine = $derived.by(() => {
    if (entity.kind === "stats" || entity.kind === "lyrics") return "";
    if (entity.kind === "stats-section") return entity.rangeLabel;
    if ((entity.kind === "artist" || entity.kind === "playlist") && !includeLibraryInfo) return "";
    const parts: string[] = [];
    if (entity.kind === "album" && albumItem) {
      const yearText = formatAlbumYear(albumItem);
      if (yearText) parts.push(yearText);
    }
    if (entity.kind === "artist") {
      parts.push(i18n.plural("collection.albumsCount", artistFullAlbumCount));
    }
    parts.push(
      entity.kind === "playlist"
        ? formatPlaylistItemCount({ kind: entity.playlistKind ?? "custom" }, songs.length)
        : i18n.plural("playlists.songsCount", songs.length),
    );
    if (totalDurationLabel) parts.push(totalDurationLabel);
    return parts.join(" • ");
  });

  let cardSeed = $derived.by(() => {
    switch (entity.kind) {
      case "album":
        return entity.albumName;
      case "playlist":
        return entity.title;
      case "artist":
        return entity.artistName;
      case "stats":
        return `stats-${entity.range}`;
      case "stats-section":
        return `stats-section-${entity.sectionTitle}`;
      case "lyrics":
        return `lyrics-${entity.song.id}`;
    }
  });

  /** Resolves a CoverStackItem (manual/automatic art, or songId lookup) to a displayable URL. */
  async function resolveCoverUrl(item: CoverStackItem): Promise<string | null> {
    if (item.artManual) return resolveArtUrl(item.artManual);
    if (item.artAutomatic) return resolveArtUrl(item.artAutomatic);
    if (item.songId !== undefined) {
      try {
        const uri = await invoke<string | null>("get_cover_art_uri", { songId: item.songId });
        return uri ? getCoverArtUrl(uri) : null;
      } catch (e) {
        console.error("Failed to load cover art for share card:", e);
        return null;
      }
    }
    return null;
  }

  /** Same portrait-then-album-cover fallback as the entity "artist" card, for
   * a single artist name — used to build a stack of *different* artists'
   * images on stats cards' Top Artists section. */
  async function resolveArtistImageUrl(name: string): Promise<string | null> {
    const artwork = await collectionStore.getExtendedArtworkForArtist(name);
    const portrait = resolveArtistPortraitUrl(
      artwork?.artist_portrait_uri,
      collectionStore.getArtistProfile(name)?.fetched_image_filename,
    );
    if (portrait) return portrait;
    const stack = getArtistCoverStack(getArtistAlbums(collectionStore.albums, name), [], 1);
    return stack[0] ? resolveCoverUrl(stack[0]) : null;
  }

  /** Resolves cover URLs for a stats Top N section — top_albums, top_songs,
   * and top_genres (representative top-album art) carry their own art fields
   * from stats_summary.rs; top_artists rows have no single canonical image
   * column so those go through resolveArtistImageUrl by name instead.
   * Candidate items are inspected up to 10 so missing art higher in the rank
   * is filled by the next ranked item rather than leaving an empty slot. */
  async function resolveTopItemsCoverUrls(
    items: StatsTopItem[],
    kind: "artist" | "album" | "song" | "genre",
    maxCovers = MOSAIC_FIT_MAX_COVERS,
  ): Promise<string[]> {
    const candidates = items.slice(0, 10);
    const urls =
      kind === "artist"
        ? await Promise.all(candidates.map((it) => resolveArtistImageUrl(it.label)))
        : await Promise.all(
            candidates.map((it) =>
              resolveCoverUrl({
                songId: it.sample_song_id ?? it.song_id ?? undefined,
                artManual: it.art_manual,
                artAutomatic: it.art_automatic,
                artEmbedded: it.art_embedded,
              }),
            ),
          );
    return urls.filter((u): u is string => !!u).slice(0, maxCovers);
  }

  /** Resolves each cover's URL, keeping its fit; covers with no art are dropped. */
  async function resolveCovers(items: CoverStackItem[]): Promise<ShareCover[]> {
    const covers = await Promise.all(
      items.map(async (item): Promise<ShareCover | null> => {
        const uri = await resolveCoverUrl(item);
        if (!uri) return null;
        return item.contain ? { uri, contain: true } : { uri };
      }),
    );
    return covers.filter((c): c is ShareCover => !!c);
  }

  async function coverToDataUri(cover: ShareCover): Promise<ShareCover | null> {
    const uri = await toDataUri(cover.uri);
    return uri ? { ...cover, uri } : null;
  }

  // URLs (later data URIs) with each cover's fit: a station logo keeps its
  // `contain` from songsToCoverStack so the card letterboxes it (#2479).
  let coverUrl = $state<ShareCover | null>(null);
  let coverStackUrls = $state<ShareCover[]>([]);

  // Seed for which covers an artist or playlist card samples (#2595). Unset, the
  // samplers use the app's per-launch seed, so the card opens with the same
  // covers as the views it was shared from; the die sets a fresh one. Not persisted.
  let coverSeed = $state<number | undefined>(undefined);
  // Covers sampled for the current artist/playlist card, the portrait excluded:
  // below two, re-sampling can't change the card, so the die is hidden.
  let shuffleableCoverCount = $state(0);

  function shuffleCovers() {
    coverSeed = Math.floor(Math.random() * 0x1_0000_0000) >>> 0;
  }

  $effect(() => {
    const seed = coverSeed;
    let cancelled = false;

    async function resolve() {
      if (entity.kind === "album") {
        const item = albumItem;
        const fallbackSongId = item?.sample_song_id ?? songs[0]?.id;
        const url = await resolveCoverUrl({
          songId: fallbackSongId,
          artManual: item?.art_manual ?? songs[0]?.art_manual,
          artAutomatic: item?.art_automatic ?? songs[0]?.art_automatic,
          artEmbedded: item?.art_embedded ?? songs.some((s) => s.art_embedded),
        });
        if (!cancelled) {
          coverUrl = url ? { uri: url } : null;
          coverStackUrls = [];
        }
      } else if (entity.kind === "artist") {
        // Matches ArtistDetailView's own hero header: when an artist portrait
        // exists, it serves as the big tile and the artist's album covers fill
        // the mosaic quarter tiles (or the fanned stack behind it). When no
        // portrait exists, the album covers themselves form the stack/mosaic.
        const stackItems = getArtistCoverStack(
          artistAlbums,
          artistSongs,
          MOSAIC_FIT_MAX_COVERS,
          seed,
        );
        const urls = await resolveCovers(stackItems);
        if (!cancelled) {
          shuffleableCoverCount = urls.length;
          if (artistPortraitUrl) {
            const portrait = { uri: artistPortraitUrl };
            coverUrl = portrait;
            coverStackUrls = urls.length > 0 ? [portrait, ...urls] : [];
          } else {
            coverUrl = urls[0] ?? null;
            coverStackUrls = urls;
          }
        }
      } else if (entity.kind === "playlist") {
        const urls = await resolveCovers(
          songsToCoverStack(entity.songs, MOSAIC_FIT_MAX_COVERS, seed),
        );
        if (!cancelled) {
          shuffleableCoverCount = urls.length;
          coverUrl = urls[0] ?? null;
          coverStackUrls = urls;
        }
      } else if (entity.kind === "lyrics") {
        const { song } = entity;
        const url = await resolveCoverUrl({
          songId: song.id,
          artManual: song.art_manual,
          artAutomatic: song.art_automatic,
          artEmbedded: song.art_embedded,
        });
        if (!cancelled) {
          coverUrl = url ? { uri: url } : null;
          coverStackUrls = [];
        }
      } else if (entity.kind === "stats-section") {
        const urls = (await resolveTopItemsCoverUrls(entity.items, entity.sectionKind)).map(
          (uri) => ({ uri }),
        );
        if (!cancelled) {
          coverUrl = urls[0] ?? null;
          coverStackUrls = urls;
        }
      } else if (!cancelled) {
        coverUrl = null;
        coverStackUrls = [];
      }
    }

    resolve();
    return () => {
      cancelled = true;
    };
  });

  let coverDataUri = $state<ShareCover | null>(null);
  let coverStackDataUris = $state<ShareCover[]>([]);
  let backgroundColors = $state<string[] | undefined>(undefined);
  let primaryColor = $state<string | undefined>(undefined);

  $effect(() => {
    const url = coverUrl;
    const stackUrls = coverStackUrls;
    let cancelled = false;

    // Check if the currently playing track/album matches what we are sharing
    const currentSong = playerStore.currentSong;
    const matchesCurrent =
      (entity.kind === "album" &&
        currentSong?.album &&
        sameAlbum(entity.albumName, currentSong.album)) ||
      (entity.kind === "artist" &&
        currentSong?.artist &&
        entity.artistName.toLowerCase() === currentSong.artist.toLowerCase()) ||
      (entity.kind === "lyrics" && currentSong?.id === entity.song.id);

    if (matchesCurrent && themeStore.artworkColors) {
      const art = themeStore.artworkColors;
      backgroundColors = [art.vibrant, art.darkVibrant, art.lightVibrant, art.muted].filter(
        (c): c is string => !!c,
      );
      primaryColor = art.primary;
    }

    if (!url && stackUrls.length === 0) {
      coverDataUri = null;
      coverStackDataUris = [];
      if (!matchesCurrent) {
        backgroundColors = undefined;
        primaryColor = undefined;
      }
      return;
    }

    Promise.all([
      url ? coverToDataUri(url) : Promise.resolve(null),
      Promise.all(stackUrls.map(coverToDataUri)),
    ]).then(async ([dataUri, stackDataUris]) => {
      if (cancelled) return;
      coverDataUri = dataUri;
      coverStackDataUris = stackDataUris.filter((c): c is ShareCover => !!c);

      if (!matchesCurrent || !themeStore.artworkColors) {
        // Extract from dataUri first (guaranteed no CORS taint in canvas), fallback to url
        const imageSource = (dataUri ?? stackDataUris[0] ?? url ?? stackUrls[0])?.uri;
        if (imageSource) {
          const colors = await extractColorsFromImage(imageSource);
          if (!cancelled) {
            backgroundColors = [
              colors.vibrant,
              colors.darkVibrant,
              colors.lightVibrant,
              colors.muted,
            ].filter((c): c is string => !!c);
            primaryColor = colors.primary;
          }
        }
      }
    });

    return () => {
      cancelled = true;
    };
  });

  // ---- Stats card ----

  let statsTotalMinutesLabel = $derived.by(() => {
    if (entity.kind !== "stats") return "";
    const n = entity.summary.total_minutes;
    return i18n.plural("stats.totalMinutes", n);
  });

  // Cover stacks for the summary card's Top Artists/Albums/Songs/Genres cells
  // — resolved separately from the entity-card coverUrl/coverStackUrls
  // pipeline above since this card needs one stack *per section* rather than
  // a single cover for the card.
  let statsArtistsCoverStack = $state<string[]>([]);
  let statsAlbumsCoverStack = $state<string[]>([]);
  let statsSongsCoverStack = $state<string[]>([]);
  let statsGenresCoverStack = $state<string[]>([]);

  async function resolveTopItemsDataUris(
    items: StatsTopItem[],
    kind: "artist" | "album" | "song" | "genre",
  ): Promise<string[]> {
    const urls = await resolveTopItemsCoverUrls(items, kind);
    const dataUris = await Promise.all(urls.map(toDataUri));
    return dataUris.filter((u): u is string => !!u);
  }

  $effect(() => {
    if (entity.kind !== "stats") {
      statsArtistsCoverStack = [];
      statsAlbumsCoverStack = [];
      statsSongsCoverStack = [];
      statsGenresCoverStack = [];
      return;
    }
    const s = entity.summary;
    let cancelled = false;
    Promise.all([
      resolveTopItemsDataUris(s.top_artists, "artist"),
      resolveTopItemsDataUris(s.top_albums, "album"),
      resolveTopItemsDataUris(s.top_songs, "song"),
      resolveTopItemsDataUris(s.top_genres, "genre"),
    ]).then(([artistDataUris, albumDataUris, songDataUris, genreDataUris]) => {
      if (cancelled) return;
      statsArtistsCoverStack = artistDataUris;
      statsAlbumsCoverStack = albumDataUris;
      statsSongsCoverStack = songDataUris;
      statsGenresCoverStack = genreDataUris;

      const topCover =
        statsAlbumsCoverStack[0] ??
        statsArtistsCoverStack[0] ??
        statsSongsCoverStack[0] ??
        statsGenresCoverStack[0];
      if (topCover && !backgroundColors) {
        extractColorsFromImage(topCover).then((colors) => {
          if (!cancelled) {
            backgroundColors = [
              colors.vibrant,
              colors.darkVibrant,
              colors.lightVibrant,
              colors.muted,
            ].filter((c): c is string => !!c);
            primaryColor = colors.primary;
          }
        });
      }
    });
    return () => {
      cancelled = true;
    };
  });

  let statsSections = $derived.by((): StatsShareCardSection[] => {
    if (entity.kind !== "stats") return [];
    const s = entity.summary;
    const toItems = (items: StatsTopItem[]) =>
      withBarPercents(items.slice(0, 5)).map((it) => ({
        label: it.label,
        secondary: it.secondary,
        percent: includeBars ? it.percent : null,
      }));
    return [
      {
        title: i18n.t("stats.topArtists", {}, "Top Artists"),
        items: toItems(s.top_artists),
        coverStackDataUris: statsArtistsCoverStack,
      },
      {
        title: i18n.t("stats.topAlbums", {}, "Top Albums"),
        items: toItems(s.top_albums),
        coverStackDataUris: statsAlbumsCoverStack,
      },
      {
        title: i18n.t("stats.topSongs", {}, "Top Songs"),
        items: toItems(s.top_songs),
        coverStackDataUris: statsSongsCoverStack,
      },
      {
        title: i18n.t("stats.topGenres", {}, "Top Genres"),
        items: toItems(s.top_genres),
        coverStackDataUris: statsGenresCoverStack,
      },
    ];
  });

  let statsClockBuckets = $derived.by((): StatsShareCardClockBucket[] => {
    if (entity.kind !== "stats") return [];
    const counts = bucketListeningClock(entity.summary.play_timestamps);
    const labels: Record<DaypartBucket, string> = {
      morning: i18n.t("stats.clockMorning", {}, "Morning"),
      afternoon: i18n.t("stats.clockAfternoon", {}, "Afternoon"),
      evening: i18n.t("stats.clockEvening", {}, "Evening"),
      latenight: i18n.t("stats.clockLateNight", {}, "Late Night"),
    };
    const order: DaypartBucket[] = ["morning", "afternoon", "evening", "latenight"];
    return order.map((k) => ({ label: labels[k], count: counts[k] ?? 0 }));
  });

  // ---- Rendering ----

  async function renderCard(scale: number): Promise<Blob | null> {
    if (entity.kind === "stats") {
      return rasterizeStatsShareCard(
        {
          aspectRatio,
          theme,
          seed: cardSeed,
          backgroundColors,
          primaryColor,
          rangeLabel: entity.rangeLabel,
          totalMinutesLabel: statsTotalMinutesLabel,
          sections: statsSections,
          clockBuckets: includeTimeOfDay ? statsClockBuckets : [],
        },
        scale,
      );
    }
    if (entity.kind === "lyrics") {
      return rasterizeLyricsShareCard(
        {
          aspectRatio,
          theme,
          seed: cardSeed,
          backgroundColors,
          primaryColor,
          lines: lyricExcerptLines,
          coverDataUri,
          title: cardTitle,
          subtitle: cardSubtitle,
        },
        scale,
      );
    }
    return rasterizeShareCard(
      {
        aspectRatio,
        theme,
        seed: cardSeed,
        backgroundColors,
        primaryColor,
        coverDataUri,
        coverStackDataUris,
        title: cardTitle,
        titleLogoDataUri,
        subtitle: cardSubtitle,
        metadataLine: cardMetadataLine,
        tracks: trackCards,
        includeTrackList: effectiveIncludeTrackList,
      },
      scale,
    );
  }

  $effect(() => {
    // Track every option the rendered card depends on so this re-runs when any changes.
    void aspectRatio;
    void theme;
    void includeTrackList;
    void includeLibraryInfo;
    void titleLogoDataUri;
    void effectiveIncludeTrackList;
    void coverDataUri;
    void coverStackDataUris;
    void backgroundColors;
    void primaryColor;
    void trackCards;
    void cardTitle;
    void cardSubtitle;
    void cardMetadataLine;
    void statsSections;
    void statsClockBuckets;
    void includeTimeOfDay;
    void statsTotalMinutesLabel;
    void lyricExcerptLines;

    let cancelled = false;
    rendering = true;
    renderCard(1.5)
      .then((blob) => {
        if (cancelled || !blob) return;
        lastBlob = blob;
        if (previewUrl) URL.revokeObjectURL(previewUrl);
        previewUrl = URL.createObjectURL(blob);
      })
      .finally(() => {
        if (!cancelled) rendering = false;
      });

    return () => {
      cancelled = true;
    };
  });

  async function getExportBlob(): Promise<Blob | null> {
    if (lastBlob) return lastBlob;
    return renderCard(3);
  }

  let exportFilename = $derived.by(() => {
    switch (entity.kind) {
      case "album":
        return entity.albumName || "album";
      case "playlist":
        return entity.title || "playlist";
      case "artist":
        return entity.artistName || "artist";
      case "stats":
        return `stats-${entity.range}`;
      case "stats-section":
        return entity.sectionTitle || "stats";
      case "lyrics":
        return `${entity.song.title || "song"}-lyrics`;
    }
  });

  async function handleCopy() {
    exporting = true;
    try {
      // Native clipboard: WebKitGTK's navigator.clipboard.write() rejects images
      // outside a fresh user gesture, so the first Copy on Linux failed.
      const blob = await getExportBlob();
      if (!blob) throw new Error("render failed");
      await invoke("copy_share_card_image", { dataBase64: await blobToBase64(blob) });
      toastStore.show(i18n.t("shareModal.copySuccess"));
    } catch (err) {
      console.error("Failed to copy share card:", err);
      toastStore.show(i18n.t("shareModal.copyError"));
    } finally {
      exporting = false;
    }
  }

  async function handleSave() {
    exporting = true;
    try {
      const blob = await getExportBlob();
      if (!blob) throw new Error("render failed");
      const savePath = await save({
        title: i18n.t("shareModal.saveDialogTitle"),
        defaultPath: `${exportFilename}-share.png`,
        filters: [{ name: "PNG Image (*.png)", extensions: ["png"] }],
      });
      if (savePath && typeof savePath === "string") {
        const base64 = await blobToBase64(blob);
        await invoke("save_share_card_image", { path: savePath, dataBase64: base64 });
        toastStore.show(i18n.t("shareModal.saveSuccess"));
      }
    } catch (err) {
      console.error("Failed to save share card:", err);
      toastStore.show(i18n.t("shareModal.saveError"));
    } finally {
      exporting = false;
    }
  }
</script>

<!-- Capped to the window (less the scrim's padding) with a scrolling body, so a short
     window can still reach Copy and Save below the preview and the lyrics picker. -->
<Modal
  {onClose}
  maxWidth="max-w-2xl"
  class="max-h-[calc(100vh-2rem)]"
  ariaLabelledby="share-modal-title"
>
  <div class="flex shrink-0 items-center justify-between px-5 py-4 border-b border-brand-border">
    <h2 id="share-modal-title" class="text-lg font-heading font-bold text-brand-text-primary">
      {i18n.t("shareModal.title")}
    </h2>
    <button
      onclick={onClose}
      title={i18n.t("shareModal.closeTooltip")}
      class="flex items-center justify-center w-8 h-8 rounded-full text-brand-text-secondary hover:text-brand-accent-text hover:bg-brand-main transition-colors cursor-pointer"
    >
      <X class="w-4 h-4" />
    </button>
  </div>

  <div class="min-h-0 overflow-y-auto p-5 flex flex-col gap-4">
    <div
      class="flex items-center justify-center bg-brand-main rounded-lg border border-brand-border p-4 min-h-[280px]"
    >
      {#if previewUrl}
        <img
          src={previewUrl}
          alt={i18n.t("shareModal.previewAlt")}
          class="max-w-full {entity.kind === 'lyrics'
            ? 'max-h-[36vh]'
            : 'max-h-[50vh]'} rounded-lg shadow-2xl {rendering
            ? 'opacity-70'
            : ''} transition-opacity"
        />
      {:else}
        <div class="text-sm text-brand-text-secondary">{i18n.t("shareModal.rendering")}</div>
      {/if}
    </div>

    {#if entity.kind === "lyrics"}
      {#snippet lineStep(label: string, delta: number, disabled: boolean, Icon: typeof Plus)}
        <button
          onclick={() => (lyricLineCount = lyricExcerpt.count + delta)}
          {disabled}
          title={label}
          aria-label={label}
          class="flex items-center justify-center w-7 h-7 rounded-full border border-brand-border text-brand-text-secondary hover:bg-brand-main hover:text-brand-text-primary transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-default disabled:hover:bg-transparent"
        >
          <Icon class="w-3.5 h-3.5" />
        </button>
      {/snippet}
      <div class="flex flex-col gap-2">
        <div class="flex items-center justify-between gap-3">
          <span
            id="share-lyrics-picker-label"
            class="text-xs font-semibold text-brand-text-secondary"
          >
            {i18n.t("shareModal.lyricsPickerLabel")}
          </span>
          <div class="flex items-center gap-1.5">
            <span class="text-xs font-semibold text-brand-text-secondary me-1">
              {i18n.t("shareModal.lyricLinesLabel")}
            </span>
            {@render lineStep(i18n.t("shareModal.fewerLines"), -1, lyricExcerpt.count <= 1, Minus)}
            <span
              class="w-5 text-center text-sm font-semibold tabular-nums text-brand-text-primary"
              aria-live="polite"
            >
              {lyricExcerpt.count}
            </span>
            {@render lineStep(i18n.t("shareModal.moreLines"), 1, !canAddLyricLine, Plus)}
          </div>
        </div>
        <ul
          use:scrollToExcerpt
          aria-labelledby="share-lyrics-picker-label"
          aria-describedby="share-lyrics-picker-hint"
          class="relative h-40 overflow-y-auto rounded-lg border border-brand-border bg-brand-main p-1"
        >
          {#each lyricLines as line, i (i)}
            {@const selected =
              i >= lyricExcerpt.start && i < lyricExcerpt.start + lyricExcerpt.count}
            <li>
              <button
                data-line={i}
                dir="auto"
                aria-pressed={selected}
                onclick={(e) => pickLyricLine(i, e.shiftKey)}
                class="w-full text-start px-3 py-1.5 rounded-md text-sm transition-colors cursor-pointer {selected
                  ? 'bg-brand-accent text-brand-accent-contrast font-semibold'
                  : 'text-brand-text-secondary hover:bg-brand-sidebar hover:text-brand-text-primary'}"
              >
                {line}
              </button>
            </li>
          {/each}
        </ul>
        <p id="share-lyrics-picker-hint" class="text-xs text-brand-text-secondary">
          {i18n.t("shareModal.lyricsPickerHint")}
        </p>
      </div>
    {/if}

    <div class="flex flex-col gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <span class="text-xs font-semibold text-brand-text-secondary me-1">
          {i18n.t("shareModal.aspectRatioLabel")}
        </span>
        {#each SHARE_ASPECT_RATIOS as ratio (ratio.id)}
          <button
            onclick={() => (aspectRatio = ratio.id)}
            class="px-3 py-1.5 rounded-full text-xs font-semibold border transition-colors cursor-pointer {aspectRatio ===
            ratio.id
              ? 'bg-brand-accent text-brand-accent-contrast border-brand-accent'
              : 'border-brand-border text-brand-text-secondary hover:bg-brand-main'}"
          >
            {ratio.id}
          </button>
        {/each}
      </div>

      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-brand-text-secondary me-1">
            {i18n.t("shareModal.themeLabel")}
          </span>
          <button
            onclick={() => (theme = "dark")}
            title={i18n.t("shareModal.themeDark")}
            class="flex items-center justify-center w-8 h-8 rounded-full border transition-colors cursor-pointer {theme ===
            'dark'
              ? 'bg-brand-accent text-brand-accent-contrast border-brand-accent'
              : 'border-brand-border text-brand-text-secondary hover:bg-brand-main'}"
          >
            <Moon class="w-4 h-4" />
          </button>
          <button
            onclick={() => (theme = "light")}
            title={i18n.t("shareModal.themeLight")}
            class="flex items-center justify-center w-8 h-8 rounded-full border transition-colors cursor-pointer {theme ===
            'light'
              ? 'bg-brand-accent text-brand-accent-contrast border-brand-accent'
              : 'border-brand-border text-brand-text-secondary hover:bg-brand-main'}"
          >
            <Sun class="w-4 h-4" />
          </button>
          {#if (entity.kind === "artist" || entity.kind === "playlist") && shuffleableCoverCount >= 2}
            <button
              onclick={shuffleCovers}
              title={i18n.t("shareModal.shuffleCovers")}
              aria-label={i18n.t("shareModal.shuffleCovers")}
              class="flex items-center justify-center w-8 h-8 ms-2 rounded-full border border-brand-border text-brand-text-secondary hover:bg-brand-main hover:text-brand-text-primary transition-colors cursor-pointer"
            >
              <DiceFive class="w-4 h-4" />
            </button>
          {/if}
        </div>

        {#if showTrackListToggle}
          <div class="flex items-center gap-2">
            <span class="text-xs font-medium text-brand-text-secondary text-end whitespace-nowrap">
              {i18n.t("shareModal.trackListToggle")}
            </span>
            <Toggle
              checked={includeTrackList}
              onchange={(v) => (includeTrackList = v)}
              label={i18n.t("shareModal.trackListToggle")}
              showOnOffLabel={false}
            />
          </div>
        {/if}
        {#if showBarsToggle}
          <div class="flex items-center gap-2">
            <span class="text-xs font-medium text-brand-text-secondary text-end whitespace-nowrap">
              {i18n.t("shareModal.barsToggle")}
            </span>
            <Toggle
              checked={includeBars}
              onchange={(v) => (includeBars = v)}
              label={i18n.t("shareModal.barsToggle")}
              showOnOffLabel={false}
            />
          </div>
        {/if}
        {#if showTimeOfDayToggle}
          <div class="flex items-center gap-2">
            <span class="text-xs font-medium text-brand-text-secondary text-end whitespace-nowrap">
              {i18n.t("shareModal.timeOfDayToggle")}
            </span>
            <Toggle
              checked={includeTimeOfDay}
              onchange={(v) => (includeTimeOfDay = v)}
              label={i18n.t("shareModal.timeOfDayToggle")}
              showOnOffLabel={false}
            />
          </div>
        {/if}
        {#if showLogoToggle}
          <div class="flex items-center gap-2">
            <span class="text-xs font-medium text-brand-text-secondary text-end whitespace-nowrap">
              {i18n.t("shareModal.logoToggle")}
            </span>
            <Toggle
              checked={useLogo}
              onchange={(v) => (useLogo = v)}
              label={i18n.t("shareModal.logoToggle")}
              showOnOffLabel={false}
            />
          </div>
        {/if}
        {#if showLibraryToggle}
          <div class="flex items-center gap-2">
            <span class="text-xs font-medium text-brand-text-secondary text-end whitespace-nowrap">
              {i18n.t("shareModal.libraryToggle")}
            </span>
            <Toggle
              checked={includeLibraryInfo}
              onchange={(v) => (includeLibraryInfo = v)}
              label={i18n.t("shareModal.libraryToggle")}
              showOnOffLabel={false}
            />
          </div>
        {/if}
      </div>
    </div>

    <div class="flex items-center justify-end gap-2 pt-2 border-t border-brand-border">
      <Button variant="secondary" onclick={handleCopy} disabled={exporting || rendering}>
        <Copy class="w-4 h-4" />
        {i18n.t("shareModal.copyButton")}
      </Button>
      <Button variant="primary" onclick={handleSave} disabled={exporting || rendering}>
        <Download class="w-4 h-4" />
        {i18n.t("shareModal.saveButton")}
      </Button>
    </div>
  </div>
</Modal>
