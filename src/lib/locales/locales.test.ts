import { describe, it, expect } from "vitest";
import { ar } from "./ar";
import { de } from "./de";
import { en } from "./en";
import { enGB } from "./en-GB";
import { enUS } from "./en-US";
import { es } from "./es";
import { fr } from "./fr";
import { frFR } from "./fr-FR";
import { hi } from "./hi";
import { it as itMessages } from "./it";
import { ptBR } from "./pt-BR";
import { ru } from "./ru";
import { uk } from "./uk";
import { zhHans } from "./zh-Hans";
import {
  BASE_LOCALE,
  LOCALES,
  MANUAL_LANGUAGES,
  catalogChain,
  ensureLocaleCatalogs,
  isLocale,
  legacyLanguageToLocale,
  localeDir,
  localeLabel,
  localePickerGroups,
  manualLanguageForLocale,
} from "./index";
import { UNCHECKED_REASON_KEYS } from "../utils/devices";

const PLURAL_CATEGORIES = new Set(["zero", "one", "two", "few", "many", "other"]);

/** A counted string: an object keyed by CLDR plural category that always has `other`. */
function isPluralObject(value: unknown): value is Record<string, string> {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return false;
  const keys = Object.keys(value);
  return keys.includes("other") && keys.every((k) => PLURAL_CATEGORIES.has(k));
}

/**
 * Recursively flattens a nested object into dotted key paths.
 * E.g. { sidebar: { home: "Home" } } -> { "sidebar.home": "Home" }
 * A plural object is a single leaf whose value is its `other` form; its other forms are checked
 * separately by `collectPlurals`.
 */
function flatten(obj: Record<string, any>, prefix = ""): Record<string, string> {
  const result: Record<string, string> = {};
  for (const [key, value] of Object.entries(obj)) {
    const fullKey = prefix ? `${prefix}.${key}` : key;
    if (isPluralObject(value)) {
      result[fullKey] = value.other;
    } else if (value !== null && typeof value === "object" && !Array.isArray(value)) {
      Object.assign(result, flatten(value, fullKey));
    } else {
      result[fullKey] = String(value);
    }
  }
  return result;
}

/** Dotted path -> category -> text for every plural object in a catalog. */
function collectPlurals(
  obj: Record<string, any>,
  prefix = "",
): Record<string, Record<string, string>> {
  const result: Record<string, Record<string, string>> = {};
  for (const [key, value] of Object.entries(obj)) {
    const fullKey = prefix ? `${prefix}.${key}` : key;
    if (isPluralObject(value)) result[fullKey] = value;
    else if (value !== null && typeof value === "object" && !Array.isArray(value))
      Object.assign(result, collectPlurals(value, fullKey));
  }
  return result;
}

/**
 * Categories a translator must supply for `tag`: those whose selected for some integer 0-1000, plus
 * `other`. Excludes CLDR's `many` for French/Spanish/Italian, which only covers multiples of a
 * million; a missing category falls back to `other` at runtime.
 */
function requiredCategories(tag: string): Set<string> {
  const rules = new Intl.PluralRules(tag);
  const required = new Set<string>(["other"]);
  for (let n = 0; n <= 1000; n++) required.add(rules.select(n));
  return required;
}

/**
 * Extracts sorted list of placeholder tokens from a string.
 * E.g. "Showing {count} songs on {date}" -> ["{count}", "{date}"]
 */
function extractPlaceholders(str: string): string[] {
  const matches = str.match(/\{(\w+)\}/g) || [];
  return [...matches].sort();
}

/**
 * Allowlist of keys whose French translation is legitimately identical to English
 * (e.g. loanwords, shared musical terminology, technical acronyms, brand names, or symbols).
 */
const IDENTICAL_OK_FR = new Set([
  "settings.formatsTitle", // "Formats"
  "settings.colorSchemeSystem",
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "onedrive.walkthroughStationsLabel",
  "settingsCards.sectionScrobbling", // loanword or brand term, spelled the same
  "settingsCards.sectionImages", // "Images" is spelled the same
  "settingsCards.version", // "Version {version}" is spelled the same
  // Vectorscope: channel letters, "Balance" and the instrument name are shared words.
  "visualizers.vectorscope",
  "visualizers.scope.centre",
  "visualizers.scope.balance",
  // VU meter: "VU" is the instrument's own marking, printed the same on every deck.
  "visualizers.vu.unit",

  "playerBar.ctrlKey", // "Ctrl"
  "smartPlaylistBuilder.fieldTempo", // "Tempo"
  "smartPlaylistBuilder.fieldFormat", // "Format"
  "organizer.chipAlbum", // Same word in this language
  "organizer.outlineAlbum", // "Album"
  "playerBar.albumHeading", // "Album"
  "organizer.chipGenre", // Same word in this language
  "notifications.settingsTitle", // "Notifications"
  "units.hz", // SI unit symbols are the same in this language
  "units.khz",
  "units.db",
  "units.lufs",
  "equalizer.importPlaceholder", // Equalizer APO sample lines, same syntax in every language
  "listenbrainz.critiquebrainzUserPlaceholder", // a URL
  "albumDetail.statsLine", // "{genre} · {year} · {duration}"
  "organizer.configStatus", // "{template} · {destination}"
  "miniplayer.queueProgress", // "{current}/{total}"
  "albumTagEditor.genreField", // "Genre"
  "artistDetail.albumsFilter", // "Albums ({count})"
  "artistDetail.epsFilter", // "EPs ({count})"
  "artistEvents.concert", // "Concert"
  "artistEvents.festival", // "Festival"
  "audioPipeline.bitPerfect", // "Bit-perfect"
  "audioPipeline.codec", // "Codec"
  "audioPipeline.normalizationGain", // "{gain} dB ({source})"
  "audioPipeline.outputFormat", // "Format"
  "auth.scrobbling", // "Scrobbling"
  "collection.albums", // "Albums ({count})"
  "collection.albumCount", // "{count} albums"
  "collection.genreCount", // "{count} genres"
  "collection.albumsCount", // "{count} albums"
  "collection.columnActions", // "Actions"
  "collection.columnAlbum", // "Album"
  "collection.columnBpm", // "BPM"
  "collection.columnFormat", // "Format"
  "collection.columnGenre", // "Genre"
  "collection.tableHeaderActions", // "Actions"
  "collection.tableHeaderAlbum", // "Album"
  "collection.tableHeaderBpm", // "BPM"
  "collection.tableHeaderFormat", // "Format"
  "collection.tableHeaderGenre", // "Genre"
  "collection.tableHeaderMusicBrainzId", // "MBID"
  "collection.tableHeaderTrack", // "#"
  "equalizer.gain", // "Gain"
  "equalizer.jazzPreset", // "Jazz"
  "equalizer.modeLabel", // "Mode"
  "equalizer.popPreset", // "Pop"
  "equalizer.clubPreset",
  "equalizer.reggaePreset",
  "equalizer.skaPreset",
  "equalizer.technoPreset",
  "equalizer.qFactor", // "Q"
  "equalizer.rockPreset", // "Rock"
  "radio.columnName", // "Station"
  "radio.columnCodec", // "Codec"
  "radio.codecFilter", // "Codec"
  "radio.columnVotes", // "Votes"
  "radio.columnGroupStation", // "Station"
  "loudness.modeAlbum", // "Album"
  "lyrics.instrumentalBadge", // "Instrumental"
  "organizer.placeholders", // "Variables"
  "organizer.presetAlternative", // "Alternative"
  "picard.customPathPlaceholder", // "C:\\Program Files\\MusicBrainz Picard\\picard.exe"
  "picard.customPathPlaceholderLinux", // "/var/lib/flatpak/exports/bin/org.musicbrainz.Picard"

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "playerBar.albumLabel", // "Album"
  "playerBar.channelsMono", // "Mono"
  "playerBar.dynamicRangeRms", // "RMS {value} dB"
  "playerBar.formatLabel", // "Format"
  "playerBar.genreLabel", // "Genre"
  "playerBar.listenbrainzAlbumLabel", // "Album"
  "playerBar.listenbrainzSectionLabel", // "ListenBrainz"
  "playerBar.mbRatingVotes", // "({count} votes)"
  "playerBar.musicbrainzReleaseTypeLabel", // "Type"
  "playerBar.musicbrainzSectionLabel", // "MusicBrainz"
  "playerBar.pause", // "Pause"
  "playerBar.repeatAlbum", // "Album"
  "playerBar.shuffleAlbums", // "Albums"
  "playerBar.volume", // "Volume"
  "playlists.activeBadgeLabel", // "Active"
  "playlists.bpmAutoPlaylist", // "BPM"
  "settings.autoPlaylistsBpm", // "BPM"
  "playlists.genreAutoPlaylist", // "Genre"
  "settings.autoPlaylistsGenre", // "Genre"
  "playlists.tableHeaderTrack", // "#"
  "settings.badgeColorCyan", // "Cyan"
  "settings.badgeColorIndigo", // "Indigo"
  "settings.badgeColorOrange", // "Orange"
  "settings.badgeIconArchive", // "Archive"
  "settings.badgeIconUsb", // "USB"
  "settings.formatMsix", // "Microsoft Store"
  "settings.simple", // "Simple"
  "settings.statsAlbums", // "Albums"
  "settings.tabSources", // "Sources"
  "settings.webdavUrlPlaceholder", // "https://cloud.example.com/remote.php/webdav"
  "shortcuts.groupNavigation", // "Navigation"
  "sidebar.albums", // "Albums"
  "sidebar.genres", // "Genres"
  "radio.genresLabel", // "Genres"
  "radio.stationCount", // "{count} stations"
  "radio.stationsCount", // "stations"
  "radio.stationLabel", // "Station"
  "smartPlaylistBuilder.fieldAlbum", // "Album"
  "smartPlaylistBuilder.fieldBpm", // "BPM"
  "smartPlaylistBuilder.fieldCompilation", // "Compilation"
  "smartPlaylistBuilder.fieldGenre", // "Genre"
  "smartPlaylistBuilder.mixWord", // "Mix"
  "smartPlaylistBuilder.fieldBpm", // "BPM"
  "smartPlaylistBuilder.opEquals", // "="
  "smartPlaylistBuilder.opGt", // ">"
  "smartPlaylistBuilder.opGte", // ">="
  "smartPlaylistBuilder.opLt", // "<"
  "smartPlaylistBuilder.opLte", // "<="
  "smartPlaylistBuilder.opNotEquals", // "!="
  "songTags.viewGenre", // "Genre"
  "stats.heatmapStatus", // "{date} — {minutes} min"
  "stats.minuteCount", // "{count} min"
  "stats.minuteUnderOne", // "< 1 min"
  "tagEditor.albumField", // "Album"
  "tagEditor.bpmField", // "BPM"
  "tagEditor.camelotHint", // "Camelot {code}"
  "tagEditor.compilationField", // "Compilation"
  "tagEditor.genreField", // "Genre"
  "tagEditor.historyActorLuminous", // "Luminous"
  "tagEditor.historyFormat", // "Format"
  "tagEditor.historySourceHeading", // "Source"
  "themes.dynamic-artwork", // "Luminous"
  "themes.sabrina", // "Sabrina"
  "topNav.searchSuggestions", // "Suggestions"
]);

const IDENTICAL_OK_IT = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "devices.convertBitrate", // Same word in this language
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "settingsCards.sectionAccount", // loanword or brand term, spelled the same
  "settingsCards.sectionScrobbling", // loanword or brand term, spelled the same
  "visualizers.vu.unit", // the instrument's own "VU" marking
  // Vectorscope: channel letters, "Balance" and the instrument name are shared words.
  "visualizers.scope.centre",

  "playerBar.ctrlKey", // "Ctrl"
  "smartPlaylistBuilder.fieldTempo", // "Tempo"
  "settings.onlineLabel", // "Online" is the usual word in this language
  "settings.offlineLabel", // "Offline" is the usual word in this language
  "organizer.chipAlbum", // Same word in this language
  "organizer.outlineAlbum", // "Album"
  "playerBar.albumHeading", // "Album"
  "units.hz", // SI unit symbols are the same in this language
  "units.khz",
  "units.db",
  "units.lufs",
  "sidebar.home", // "Home"
  "collection.tableHeaderTrack", // "#"
  "collection.tableHeaderAlbum", // "Album"
  "collection.albumPlaylistName", // "Album: {name}"
  "collection.columnBitrate", // "Bitrate"
  "radio.sortBitrate", // "Bitrate"
  "radio.columnCodec", // "Codec"
  "radio.codecFilter", // "Codec"
  "radio.columnBitrate", // "Bitrate"
  "radio.columnGroupDirectory", // "Directory"
  "collection.columnBpm", // "BPM"
  "collection.booleanNo", // "No"
  "collection.columnAlbum", // "Album"
  "collection.tableHeaderBitrate", // "Bitrate"
  "collection.tableHeaderBpm", // "BPM"
  "collection.tableHeaderMusicBrainzId", // "MBID"
  "settings.aboutAppName", // "Luminous Music Player"
  "settings.formatMsix", // "Microsoft Store"
  "settings.updateBuildLabel", // "build {hash}"
  "settings.badgeIconCloud", // "Cloud / NAS"
  "settings.badgeIconComputer", // "Computer"
  "settings.badgeIconUsb", // "USB"
  "settings.webdavUrlPlaceholder", // "https://cloud.example.com/remote.php/webdav"
  "settings.subsonicUrlPlaceholder", // "https://music.example.com"
  "settings.subsonicPassword", // "Password"
  "settings.subsonicPasswordPlaceholder", // "Password"
  "settings.subsonicAuthPassword", // "Password (legacy)"
  "playlists.tableHeaderTrack", // "#"
  "playlists.populationModeTitleFormat", // "{base} {suffix}"
  "playlists.bpmAutoPlaylist", // "BPM"
  "settings.autoPlaylistsBpm", // "BPM"
  "playlists.playlistTypeLabel", // "Playlist"
  "stats.minuteCount", // "{count} min"
  "stats.minuteUnderOne", // "< 1 min"
  "stats.heatmapStatus", // "{date} — {minutes} min"
  "playerBar.repeatAlbum", // "Album"
  "playerBar.repeatPlaylist", // "Playlist"
  "playerBar.volume", // "Volume"
  "playerBar.volumeWithValue", // "Volume: {value}%"
  "playerBar.albumLabel", // "Album"
  "playerBar.bitrateLabel", // "Bitrate"
  "playerBar.channelsMono", // "Mono"
  "playerBar.channelsStereo", // "Stereo"
  "playerBar.dynamicRangeRms", // "RMS {value} dB"
  "playerBar.musicbrainzSectionLabel", // "MusicBrainz"
  "playerBar.wikipediaSectionLabel", // "Wikipedia"
  "playerBar.listenbrainzSectionLabel", // "ListenBrainz"
  "playerBar.listenbrainzAlbumLabel", // "Album"
  "miniplayer.title", // "Miniplayer"
  "tagEditor.albumField", // "Album"
  "tagEditor.bpmField", // "BPM"
  "tagEditor.camelotHint", // "Camelot {code}"
  "equalizer.presetLabel", // "Preset"
  "equalizer.popPreset", // "Pop"
  "equalizer.clubPreset",
  "equalizer.dancePreset",
  "equalizer.reggaePreset",
  "equalizer.skaPreset",
  "equalizer.softRockPreset",
  "equalizer.technoPreset",
  "equalizer.rockPreset", // "Rock"
  "equalizer.jazzPreset", // "Jazz"
  "equalizer.importPlaceholder", // "Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0
  "equalizer.qFactor", // "Q"
  "equalizer.kindPeak", // "Peak"
  "equalizer.kindLowShelf", // "Low shelf"
  "equalizer.kindHighShelf", // "High shelf"
  "loudness.modeAlbum", // "Album"
  "themes.dynamic-artwork", // "Luminous"
  "themes.sabrina", // "Sabrina"
  "artistEvents.festival", // "Festival"
  "artistEvents.tour", // "Tour"
  "markdownEditor.linkText", // "link"
  "albumDetail.statsLine", // "{genre} · {year} · {duration}"
  "organizer.configStatus", // "{template} · {destination}"
  "miniplayer.queueProgress", // "{current}/{total}"

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "picard.customPathPlaceholder", // "C:\\Program Files\\MusicBrainz Picard\\picard.exe"
  "picard.customPathPlaceholderLinux", // "/var/lib/flatpak/exports/bin/org.musicbrainz.Picard"
  "listenbrainz.critiquebrainzUserPlaceholder", // "https://critiquebrainz.org/user/..."
  "smartPlaylistBuilder.mixWord", // "Mix"
  "smartPlaylistBuilder.playlistWord", // "Playlist"
  "smartPlaylistBuilder.fieldAlbum", // "Album"
  "smartPlaylistBuilder.fieldBitrate", // "Bitrate"
  "smartPlaylistBuilder.fieldBpm", // "BPM"
  "smartPlaylistBuilder.fieldCompilation", // "Compilation"
  "smartPlaylistBuilder.fieldBpm", // "BPM"
  "smartPlaylistBuilder.opEquals", // "="
  "smartPlaylistBuilder.opNotEquals", // "!="
  "smartPlaylistBuilder.opGte", // ">="
  "smartPlaylistBuilder.opLte", // "<="
  "smartPlaylistBuilder.opGt", // ">"
  "smartPlaylistBuilder.opLt", // "<"
  "audioPipeline.codec", // "Codec"
  "audioPipeline.bitrate", // "Bitrate"
  "audioPipeline.normalizationGain", // "{gain} dB ({source})"
  "audioPipeline.outputBackend", // "Backend"
  "audioPipeline.bitPerfect", // "Bit-perfect"
  "audioPipeline.volumeHardware", // "Hardware (bit-perfect)"
  "audioPipeline.volumeSoftware", // "Software"
  "auth.scrobbling", // "Scrobbling"
  "tagEditor.historyActorLuminous", // "Luminous"
]);

const IDENTICAL_OK_ES = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "settingsCards.sectionScrobbling", // loanword or brand term, spelled the same
  "visualizers.vu.unit", // the instrument's own "VU" marking
  // Vectorscope: channel letters, "Balance" and the instrument name are shared words.
  "visualizers.scope.centre",
  "visualizers.scope.balance",

  "playerBar.playbackSpeedNormal", // "Normal" is the same word in this language
  "playerBar.ctrlKey", // "Ctrl"
  "smartPlaylistBuilder.fieldTempo", // "Tempo"
  "units.hz", // SI unit symbols are the same in this language
  "units.khz",
  "units.db",
  "units.lufs",
  "collection.tableHeaderTrack", // "#"
  "collection.columnBpm", // "BPM"
  "collection.booleanNo", // "No"
  "collection.tableHeaderBpm", // "BPM"
  "collection.tableHeaderMusicBrainzId", // "MBID"
  "settings.tabGeneral", // "General"
  "settings.aboutAppName", // "Luminous Music Player"
  "settings.formatMsix", // "Microsoft Store"
  "settings.badgeIconUsb", // "USB"
  "settings.webdavUrlPlaceholder", // a URL
  "settings.subsonicUrlPlaceholder", // a URL
  "playlists.tableHeaderTrack", // "#"
  "playlists.populationModeTitleFormat", // "{base} {suffix}"
  "playlists.bpmAutoPlaylist", // "BPM"
  "settings.autoPlaylistsBpm", // "BPM"
  "lyrics.instrumentalBadge", // "Instrumental"
  "lyrics.sourceManual", // "Manual"
  "stats.minuteCount", // "{count} min"
  "stats.minuteUnderOne", // "< 1 min"
  "stats.heatmapStatus", // "{date} — {minutes} min"
  "playerBar.channelsMono", // "Mono"
  "playerBar.dynamicRangeRms", // "RMS {value} dB"
  "playerBar.musicbrainzSectionLabel", // "MusicBrainz"
  "playerBar.wikipediaSectionLabel", // "Wikipedia"
  "playerBar.listenbrainzSectionLabel", // "ListenBrainz"
  "tagEditor.bpmField", // "BPM"
  "tagEditor.camelotHint", // "Camelot {code}"
  "equalizer.popPreset", // "Pop"
  "equalizer.clubPreset",
  "equalizer.dancePreset",
  "equalizer.reggaePreset",
  "equalizer.skaPreset",
  "equalizer.technoPreset",
  "equalizer.rockPreset", // "Rock"
  "equalizer.jazzPreset", // "Jazz"
  "equalizer.importPlaceholder", // Equalizer APO sample lines, same syntax in every language
  "equalizer.qFactor", // "Q"
  "themes.dynamic-artwork", // "Luminous"
  "themes.sabrina", // "Sabrina"
  "artistEvents.festival", // "Festival"
  "albumDetail.statsLine", // "{genre} · {year} · {duration}"
  "organizer.configStatus", // "{template} · {destination}"
  "miniplayer.queueProgress", // "{current}/{total}"
  "organizer.placeholders", // "Variables"
  "organizer.statusError", // "Error"

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "picard.customPathPlaceholder", // a Windows path
  "picard.customPathPlaceholderLinux", // a Linux path
  "listenbrainz.critiquebrainzUserPlaceholder", // a URL
  "smartPlaylistBuilder.fieldBpm", // "BPM"
  "smartPlaylistBuilder.opEquals", // "="
  "smartPlaylistBuilder.opNotEquals", // "!="
  "smartPlaylistBuilder.opGte", // ">="
  "smartPlaylistBuilder.opLte", // "<="
  "smartPlaylistBuilder.opGt", // ">"
  "smartPlaylistBuilder.opLt", // "<"
  "audioPipeline.normalizationGain", // "{gain} dB ({source})"
  "audioPipeline.bitPerfect", // "Bit-perfect, a term of art"
  "audioPipeline.volumeSoftware", // "Software"
  "auth.scrobbling", // "Scrobbling"
  "tagEditor.historyActorLuminous", // "Luminous"
]);

// Cognates, loanwords and technical terms Windows and the field also leave in English, plus brands, acronyms and symbols.
const IDENTICAL_OK_DE = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "onedrive.walkthroughPlaylistsLabel",
  "devices.convertBitrate", // Same word in this language
  "settingsCards.sectionScrobbling", // loanword or brand term, spelled the same
  "settingsCards.version", // "Version {version}" is spelled the same
  "support.extraRedbubbleCategory", // "Shop" is the standard German term for an online store
  "settings.addonThemes", // "Add-ons" is the standard German term
  "visualizers.vu.unit", // the instrument's own "VU" marking
  // Vectorscope: channel letters, "Balance" and the instrument name are shared words.
  "visualizers.scope.left",
  "visualizers.scope.right",
  "visualizers.scope.balance",

  "playerBar.liveBadge", // "Live" is the usual word in this language
  "playerBar.playbackSpeedNormal", // "Normal" is the same word in this language
  "smartPlaylistBuilder.fieldTempo", // "Tempo"
  "smartPlaylistBuilder.fieldFormat", // "Format"
  "devices.groupPlaylists", // Same word in this language
  "devices.playlistsRow", // Same word in this language
  "settings.onlineLabel", // "Online" is the usual word in this language
  "settings.offlineLabel", // "Offline" is the usual word in this language
  "settings.textFilesFilter", // Same word in this language
  "collection.columnSelectorMetatags", // Same word in this language
  "organizer.chipAlbum", // Same word in this language
  "organizer.outlineAlbum", // "Album"
  "playerBar.albumHeading", // "Album"
  "organizer.chipGenre", // Same word in this language
  "units.hz", // SI unit symbols are the same in this language
  "units.khz",
  "units.db",
  "units.lufs",
  "sidebar.genres",
  "radio.genresLabel", // "Genres"
  "radio.sortName", // "Name"
  "radio.sortBitrate", // "Bitrate"
  "radio.columnTags", // "Tags"
  "radio.columnCodec", // "Codec"
  "radio.codecFilter", // "Codec"
  "radio.columnBitrate", // "Bitrate"
  "radio.columnStatus", // "Status"
  "sidebar.scanningPhaseLabel",
  "collection.tableHeaderTrack",
  "collection.tableHeaderAlbum",
  "collection.albumPlaylistName",
  "collection.columnFormat",
  "collection.columnGenre",
  "collection.columnBitrate",
  "collection.columnBpm",
  "collection.columnAlbum",
  "collection.tableHeaderFormat",
  "collection.tableHeaderGenre",
  "collection.tableHeaderBitrate",
  "collection.tableHeaderBpm",
  "collection.tableHeaderMusicBrainzId",
  "settings.tabSystem",
  "settings.tabEqualizer",
  "settings.aboutAppName",
  "settings.systemTitle",
  "settings.formatMsix",
  "settings.badgeIconCloud",
  "settings.badgeIconComputer",
  "settings.badgeIconUsb",
  "settings.badgeIconDisc",
  "settings.badgeColorOrange",
  "settings.badgeColorCyan",
  "settings.badgeColorIndigo",
  "settings.addonBadge",
  "settings.scanningPhase",
  "settings.webdavUrlPlaceholder",
  "settings.subsonicUrlPlaceholder",
  "playlists.sortLabelName",
  "playlists.tableHeaderTrack",
  "playlists.populationModeTitleFormat",
  "playlists.populationModeFamiliar",
  "playlists.genreAutoPlaylist",
  "settings.autoPlaylistsGenre",
  "settings.autoPlaylistsBpm",
  "playlists.bpmAutoPlaylist",
  "lyrics.instrumentalBadge",
  "playerBar.pause",
  "playerBar.repeatAlbum",
  "playerBar.albumLabel",
  "playerBar.bitrateLabel",
  "playerBar.channelsMono",
  "playerBar.channelsStereo",
  "playerBar.genreLabel",
  "playerBar.formatLabel",
  "playerBar.dynamicRangeRms",
  "playerBar.musicbrainzSectionLabel",
  "playerBar.barcodeLabel",
  "playerBar.wikipediaSectionLabel",
  "playerBar.listenbrainzSectionLabel",
  "playerBar.listenbrainzAlbumLabel",
  "miniplayer.title",
  "tagEditor.albumField",
  "tagEditor.genreField",
  "tagEditor.discField",
  "albumDetail.discHeading", // "Disc {disc}"
  "albumDetail.discHeadingWithSubtitle", // "Disc {disc} — {subtitle}"
  "tagEditor.bpmField",
  "tagEditor.camelotHint", // "Camelot {code}"
  "albumTagEditor.genreField",
  "equalizer.popPreset",
  "equalizer.clubPreset",
  "equalizer.dancePreset",
  "equalizer.livePreset",
  "equalizer.partyPreset",
  "equalizer.reggaePreset",
  "equalizer.skaPreset",
  "equalizer.technoPreset",
  "equalizer.rockPreset",
  "equalizer.jazzPreset",
  "equalizer.importPlaceholder",
  "equalizer.qFactor",
  "equalizer.nodeAriaLabel",
  "loudness.modeAlbum",
  "themes.dynamic-artwork",
  "themes.system",
  "themes.sabrina",
  "artistDetail.links",
  "artistDetail.tags",
  "artistDetail.epsFilter",
  "artistDetail.singlesFilter",
  "artistEvents.viewTickets",
  "artistEvents.viewDetails",
  "artistEvents.festival",
  "artistProfileEditor.website",
  "artistProfileEditor.socialLinks",
  "albumDetail.statsLine",
  "organizer.configStatus",
  "miniplayer.queueProgress",
  "songTags.viewGenre",
  "songTags.viewTags",
  "songTags.sortName",
  "organizer.colStatus",

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "picard.customPathPlaceholder",
  "picard.customPathPlaceholderLinux",
  "listenbrainz.critiquebrainzUserPlaceholder",
  "smartPlaylistBuilder.mixWord",
  "smartPlaylistBuilder.fieldAlbum",
  "smartPlaylistBuilder.fieldGenre",
  "smartPlaylistBuilder.fieldBitrate",
  "smartPlaylistBuilder.fieldBpm",
  "smartPlaylistBuilder.opEquals",
  "smartPlaylistBuilder.opNotEquals",
  "smartPlaylistBuilder.opGte",
  "smartPlaylistBuilder.opLte",
  "smartPlaylistBuilder.opGt",
  "smartPlaylistBuilder.opLt",
  "shortcuts.groupNavigation",
  "audioPipeline.codec",
  "audioPipeline.bitrate",
  "audioPipeline.decoder",
  "audioPipeline.resampling",
  "audioPipeline.normalizationGain",
  "audioPipeline.outputFormat",
  "audioPipeline.bitPerfect",
  "audioPipeline.volumeSoftware",
  "auth.scrobbling",
  "tagEditor.historyActorLuminous",
  "tagEditor.historyFormat",
  "home.mixes", // "Mixes" (same loanword used in "Mixes des Tages")
]);

// Brands, acronyms, units, symbols and example URLs or paths that Ukrainian leaves as they are.
const IDENTICAL_OK_UK = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "visualizers.vu.unit", // the instrument's own "VU" marking
  "playerBar.ctrlKey", // "Ctrl"
  "units.lufs", // Loudness unit, written in Latin letters
  "collection.columnBpm", // BPM
  "collection.tableHeaderBpm", // BPM
  "collection.tableHeaderMusicBrainzId", // MBID
  "settings.aboutAppName", // the app name
  "settings.formatMsix", // Microsoft Store
  "settings.formatAppImage", // Linux AppImage
  "settings.badgeIconUsb", // USB
  "settings.webdavUrlPlaceholder", // an example URL
  "settings.subsonicUrlPlaceholder", // an example URL
  "playlists.populationModeTitleFormat", // "{base} {suffix}"
  "playlists.bpmAutoPlaylist", // BPM
  "settings.autoPlaylistsBpm", // BPM
  "playerBar.musicbrainzSectionLabel", // MusicBrainz
  "playerBar.listenbrainzSectionLabel", // ListenBrainz
  "tagEditor.bpmField", // BPM
  "tagEditor.camelotHint", // "Camelot {code}"
  "equalizer.importPlaceholder", // Equalizer APO sample lines, same syntax in every language
  "equalizer.qFactor", // Q
  "themes.dynamic-artwork", // "Luminous"
  "themes.sabrina", // a theme name
  "albumDetail.statsLine", // "{genre} · {year} · {duration}"
  "organizer.configStatus", // "{template} · {destination}"
  "miniplayer.queueProgress", // "{current}/{total}"

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "picard.customPathPlaceholder", // a Windows path
  "picard.customPathPlaceholderLinux", // a Linux path
  "listenbrainz.critiquebrainzUserPlaceholder", // a URL
  "smartPlaylistBuilder.fieldBpm", // BPM
  "smartPlaylistBuilder.opEquals", // "="
  "smartPlaylistBuilder.opNotEquals", // "!="
  "smartPlaylistBuilder.opGte", // ">="
  "smartPlaylistBuilder.opLte", // "<="
  "smartPlaylistBuilder.opGt", // ">"
  "smartPlaylistBuilder.opLt", // "<"
  "audioPipeline.bitPerfect", // Bit-perfect
  "tagEditor.historyActorLuminous", // Luminous
]);

// Brands, acronyms, units, symbols and example URLs or paths that Russian leaves as they are.
const IDENTICAL_OK_RU = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "visualizers.vu.unit", // the instrument's own "VU" marking
  "playerBar.ctrlKey", // "Ctrl"
  "units.lufs", // Loudness unit, written in Latin letters
  "collection.columnBpm", // BPM
  "collection.tableHeaderBpm", // BPM
  "collection.tableHeaderMusicBrainzId", // MBID
  "settings.aboutAppName", // the app name
  "settings.formatMsix", // Microsoft Store
  "settings.formatAppImage", // Linux AppImage
  "settings.badgeIconUsb", // USB
  "settings.webdavUrlPlaceholder", // an example URL
  "settings.subsonicUrlPlaceholder", // an example URL
  "playlists.populationModeTitleFormat", // "{base} {suffix}"
  "playlists.bpmAutoPlaylist", // BPM
  "settings.autoPlaylistsBpm", // BPM
  "playerBar.musicbrainzSectionLabel", // MusicBrainz
  "playerBar.listenbrainzSectionLabel", // ListenBrainz
  "tagEditor.bpmField", // BPM
  "tagEditor.camelotHint", // "Camelot {code}"
  "equalizer.importPlaceholder", // Equalizer APO sample lines, same syntax in every language
  "equalizer.qFactor", // Q
  "themes.dynamic-artwork", // "Luminous"
  "themes.sabrina", // a theme name
  "albumDetail.statsLine", // "{genre} · {year} · {duration}"
  "organizer.configStatus", // "{template} · {destination}"
  "miniplayer.queueProgress", // "{current}/{total}"

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "picard.customPathPlaceholder", // a Windows path
  "picard.customPathPlaceholderLinux", // a Linux path
  "listenbrainz.critiquebrainzUserPlaceholder", // a URL
  "smartPlaylistBuilder.fieldBpm", // BPM
  "smartPlaylistBuilder.opEquals", // "="
  "smartPlaylistBuilder.opNotEquals", // "!="
  "smartPlaylistBuilder.opGte", // ">="
  "smartPlaylistBuilder.opLte", // "<="
  "smartPlaylistBuilder.opGt", // ">"
  "smartPlaylistBuilder.opLt", // "<"
  "audioPipeline.bitPerfect", // Bit-perfect
  "tagEditor.historyActorLuminous", // Luminous
]);

// Cognates, loanwords, units, brands, symbols and example URLs/paths that Brazilian Portuguese leaves as they are.
const IDENTICAL_OK_PT_BR = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "fades.crossfadeModeCrossfade", // the feature name, or a shared term
  "audioPipeline.transitionCrossfade", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "onedrive.walkthroughPlaylistsLabel",
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "settingsCards.sectionPlaylists", // "Playlists" is the usual Brazilian Portuguese word
  "settingsCards.sectionScrobbling", // loanword or brand term, spelled the same
  "visualizers.vu.unit",
  "visualizers.scope.centre",
  "playerBar.ctrlKey",
  "collection.tableHeaderTrack",
  "playlists.tableHeaderTrack",
  "smartPlaylistBuilder.opEquals",
  "smartPlaylistBuilder.opNotEquals",
  "smartPlaylistBuilder.opGte",
  "smartPlaylistBuilder.opLte",
  "smartPlaylistBuilder.opGt",
  "smartPlaylistBuilder.opLt",
  "miniplayer.queueProgress",
  "playlists.populationModeTitleFormat",
  "albumDetail.statsLine",
  "organizer.configStatus",
  "audioPipeline.normalizationGain",
  "playerBar.dynamicRangeRms",
  "stats.heatmapStatus",
  "equalizer.qFactor",
  "equalizer.importPlaceholder",
  "settings.webdavUrlPlaceholder",
  "settings.subsonicUrlPlaceholder",
  "listenbrainz.critiquebrainzUserPlaceholder",
  "picard.customPathPlaceholder",
  "picard.customPathPlaceholderLinux",
  "units.hz",
  "units.khz",
  "units.db",
  "units.lufs",
  "stats.minuteCount",
  "stats.minuteUnderOne",
  "collection.columnBpm",
  "collection.tableHeaderBpm",
  "collection.tableHeaderMusicBrainzId",
  "playlists.bpmAutoPlaylist",
  "settings.autoPlaylistsBpm",
  "tagEditor.bpmField",
  "smartPlaylistBuilder.fieldBpm",
  "settings.badgeIconUsb",
  "settings.aboutAppName",
  "settings.formatMsix",
  "themes.dynamic-artwork",
  "themes.sabrina",
  "tagEditor.historyActorLuminous",
  "tagEditor.camelotHint",
  "playerBar.musicbrainzSectionLabel",
  "playerBar.listenbrainzSectionLabel",

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "sidebar.playlists",
  "devices.groupPlaylists",
  "devices.playlistsRow",
  "topNav.fileFilterPlaylists",
  "playlists.title",
  "playlists.playlistCount",
  "playlists.activePlaylistTitle",
  "playlists.playlistTypeLabel",
  "playerBar.repeatPlaylist",
  "smartPlaylistBuilder.playlistWord",
  "curation.playlistCountLabel",
  "home.mixes",
  "smartPlaylistBuilder.mixWord",
  "artistDetail.tags",
  "artistDetail.links",
  "artistProfileEditor.socialLinks",
  "songTags.viewTags",
  "curation.tagsLabel",
  "radio.columnTags",
  "markdownEditor.linkText",
  "collection.columnSelectorMetatags",
  "files.filterHelpStatusLabel",
  "organizer.colStatus",
  "radio.columnStatus",
  "lyrics.instrumentalBadge",
  "lyrics.sourceManual",
  "playerBar.volume",
  "playerBar.volumeWithValue",
  "playerBar.channelsMono",
  "audioPipeline.channelsMono",
  "audioPipeline.channelsCount",
  "playerBar.playbackSpeedNormal",
  "miniplayer.title",
  "equalizer.popPreset",
  "equalizer.dancePreset",
  "equalizer.reggaePreset",
  "equalizer.skaPreset",
  "equalizer.technoPreset",
  "equalizer.rockPreset",
  "equalizer.jazzPreset",
  "artistDetail.epsFilter",
  "artistDetail.singlesFilter",
  "artistEvents.festival",
  "audioPipeline.codec",
  "radio.codecFilter",
  "radio.columnCodec",
  "audioPipeline.bitPerfect",
  "audioPipeline.volumeHardware",
  "audioPipeline.volumeSoftware",
  "auth.scrobbling",
]);

// Units, acronyms, brands, symbols and example URLs/paths that Hindi leaves in Latin script.
const IDENTICAL_OK_HI = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "visualizers.vu.unit",
  "units.hz",
  "units.khz",
  "units.db",
  "units.lufs",
  "equalizer.qFactor",
  "collection.tableHeaderTrack",
  "playlists.tableHeaderTrack",
  "collection.columnBpm",
  "collection.tableHeaderBpm",
  "playlists.bpmAutoPlaylist",
  "settings.autoPlaylistsBpm",
  "tagEditor.bpmField",
  "smartPlaylistBuilder.fieldBpm",
  "collection.columnMusicBrainzId",
  "collection.tableHeaderMusicBrainzId",
  "settings.badgeIconUsb",
  "playerBar.ctrlKey",
  "smartPlaylistBuilder.opEquals",
  "smartPlaylistBuilder.opNotEquals",
  "smartPlaylistBuilder.opGte",
  "smartPlaylistBuilder.opLte",
  "smartPlaylistBuilder.opGt",
  "smartPlaylistBuilder.opLt",
  "settings.aboutAppName",
  "settings.formatMsix",
  "settings.formatAppImage",
  "playerBar.musicbrainzSectionLabel",
  "playerBar.listenbrainzSectionLabel",
  "tagEditor.historyActorLuminous",

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "themes.dynamic-artwork",
  "themes.sabrina",
  "tagEditor.camelotHint",
  "settings.webdavUrlPlaceholder",
  "settings.subsonicUrlPlaceholder",
  "listenbrainz.critiquebrainzUserPlaceholder",
  "picard.customPathPlaceholder",
  "picard.customPathPlaceholderLinux",
  "equalizer.importPlaceholder",
  "playlists.populationModeTitleFormat",
  "albumDetail.statsLine",
  "organizer.configStatus",
  "miniplayer.queueProgress",
  "playerBar.dynamicRangeRms",
  "audioPipeline.normalizationGain",
]);

// Brands, acronyms, units, symbols and example URLs/paths that Simplified Chinese leaves in Latin script.
const IDENTICAL_OK_ZH_HANS = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "audioPipeline.transitionTempos", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "collection.tableHeaderTrack",
  "playlists.tableHeaderTrack",
  "smartPlaylistBuilder.opEquals",
  "smartPlaylistBuilder.opNotEquals",
  "smartPlaylistBuilder.opGte",
  "smartPlaylistBuilder.opLte",
  "smartPlaylistBuilder.opGt",
  "smartPlaylistBuilder.opLt",
  "units.hz",
  "units.khz",
  "units.db",
  "units.lufs",
  "visualizers.vu.unit",
  "equalizer.qFactor",
  "playerBar.dynamicRangeRms",
  "audioPipeline.normalizationGain",
  "collection.columnBpm",
  "collection.tableHeaderBpm",
  "playlists.bpmAutoPlaylist",
  "settings.autoPlaylistsBpm",
  "tagEditor.bpmField",
  "smartPlaylistBuilder.fieldBpm",
  "collection.columnMusicBrainzId",
  "collection.tableHeaderMusicBrainzId",
  "settings.badgeIconUsb",
  "settings.formatMsix",
  "settings.formatAppImage",
  "playerBar.ctrlKey",
  "playerBar.musicbrainzSectionLabel",
  "playerBar.listenbrainzSectionLabel",

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "tagEditor.historyActorLuminous",
  "themes.dynamic-artwork",
  "themes.sabrina",
  "albumDetail.statsLine",
  "organizer.configStatus",
  "miniplayer.queueProgress",
  "playlists.populationModeTitleFormat",
  "tagEditor.camelotHint",
  "equalizer.importPlaceholder",
  "settings.webdavUrlPlaceholder",
  "settings.subsonicUrlPlaceholder",
  "listenbrainz.critiquebrainzUserPlaceholder",
  "picard.customPathPlaceholder",
  "picard.customPathPlaceholderLinux",
]);

// Brands, acronyms, units, symbols and example URLs/paths that Arabic leaves in Latin script.
const IDENTICAL_OK_AR = new Set<string>([
  "files.kind.onedrive",
  "fades.crossfadeModeAutomix", // the feature name, or a shared term
  "visualizers.shaderPresets", // the add-on's product name
  "visualizers.shaderBundledGroup", // "Luminous" brand name
  "settings.backgroundTaskProgress", // "{completed} / {total} ({percent}%)"
  "collection.tableHeaderTrack",
  "playlists.tableHeaderTrack",
  "collection.columnBpm",
  "collection.tableHeaderBpm",
  "settings.autoPlaylistsBpm",
  "playlists.bpmAutoPlaylist",
  "tagEditor.bpmField",
  "smartPlaylistBuilder.fieldBpm",
  "collection.tableHeaderMusicBrainzId",
  "units.lufs",
  "visualizers.vu.unit",
  "equalizer.qFactor",
  "playerBar.ctrlKey",
  "smartPlaylistBuilder.opEquals",
  "smartPlaylistBuilder.opNotEquals",
  "smartPlaylistBuilder.opGte",
  "smartPlaylistBuilder.opLte",
  "smartPlaylistBuilder.opGt",
  "smartPlaylistBuilder.opLt",
  "settings.aboutAppName",
  "tagEditor.historyActorLuminous",
  "themes.dynamic-artwork",
  "themes.sabrina",
  "settings.formatMsix",
  "settings.formatAppImage",
  "settings.badgeIconUsb",
  "playerBar.musicbrainzSectionLabel",
  "playerBar.listenbrainzSectionLabel",

  "ffmpeg.customPathPlaceholder",

  "ffmpeg.customPathPlaceholderLinux",
  "playlists.populationModeTitleFormat",
  "miniplayer.queueProgress",
  "albumDetail.statsLine",
  "organizer.configStatus",
  "settings.webdavUrlPlaceholder",
  "settings.subsonicUrlPlaceholder",
  "listenbrainz.critiquebrainzUserPlaceholder",
  "picard.customPathPlaceholder",
  "picard.customPathPlaceholderLinux",
  "equalizer.importPlaceholder",
]);

const CATALOGS = [
  { name: "Arabic", tag: "ar", file: "ar.ts", messages: ar, identicalOk: IDENTICAL_OK_AR },
  { name: "German", tag: "de", file: "de.ts", messages: de, identicalOk: IDENTICAL_OK_DE },
  { name: "Spanish", tag: "es", file: "es.ts", messages: es, identicalOk: IDENTICAL_OK_ES },
  { name: "French", tag: "fr-CA", file: "fr.ts", messages: fr, identicalOk: IDENTICAL_OK_FR },
  {
    name: "French (France)",
    tag: "fr",
    file: "fr-FR.ts",
    messages: frFR,
    identicalOk: IDENTICAL_OK_FR,
  },
  { name: "Hindi", tag: "hi", file: "hi.ts", messages: hi, identicalOk: IDENTICAL_OK_HI },
  { name: "Italian", tag: "it", file: "it.ts", messages: itMessages, identicalOk: IDENTICAL_OK_IT },
  {
    name: "Portuguese (Brazil)",
    tag: "pt-BR",
    file: "pt-BR.ts",
    messages: ptBR,
    identicalOk: IDENTICAL_OK_PT_BR,
  },
  { name: "Ukrainian", tag: "uk", file: "uk.ts", messages: uk, identicalOk: IDENTICAL_OK_UK },
  { name: "Russian", tag: "ru", file: "ru.ts", messages: ru, identicalOk: IDENTICAL_OK_RU },
  {
    name: "Chinese (Simplified)",
    tag: "zh-Hans",
    file: "zh-Hans.ts",
    messages: zhHans,
    identicalOk: IDENTICAL_OK_ZH_HANS,
  },
];

describe.each(CATALOGS)(
  "Locale translation completeness and integrity: $name",
  ({ name, tag, file, messages, identicalOk }) => {
    const flatEn = flatten(en);
    const flatLoc = flatten(messages);

    it(`every key in en.ts has a corresponding translation in ${file}`, () => {
      const missing = Object.keys(flatEn).filter((key) => !(key in flatLoc));
      expect(
        missing,
        `Missing ${name} translations in src/lib/locales/${file} for the following keys:\n${missing.map((k) => `  - ${k}`).join("\n")}`,
      ).toEqual([]);
    });

    it(`${file} contains no stale keys that do not exist in en.ts`, () => {
      const stale = Object.keys(flatLoc).filter((key) => !(key in flatEn));
      expect(
        stale,
        `Stale keys found in src/lib/locales/${file} that no longer exist in en.ts:\n${stale.map((k) => `  - ${k}`).join("\n")}`,
      ).toEqual([]);
    });

    it(`${file} values differ from en.ts unless explicitly allowlisted`, () => {
      const untranslated = Object.keys(flatEn).filter((key) => {
        return key in flatLoc && flatEn[key] === flatLoc[key] && !identicalOk.has(key);
      });

      expect(
        untranslated,
        `The following ${name} translations are identical to English. If this is legitimately the same word in ${name} (or a symbol/brand name), add the key to that locale's identical-text allowlist in src/lib/locales/locales.test.ts:\n${untranslated
          .map((k) => `  - ${k}: "${flatEn[k]}"`)
          .join("\n")}`,
      ).toEqual([]);
    });

    it("every allowlisted key is still identical and exists in en.ts", () => {
      const unneeded = [...identicalOk].filter((key) => {
        return !(key in flatEn) || !(key in flatLoc) || flatEn[key] !== flatLoc[key];
      });

      expect(
        unneeded,
        `The following ${name} allowlist keys no longer match or no longer exist; remove them from the allowlist in src/lib/locales/locales.test.ts:\n${unneeded
          .map((k) => `  - ${k}`)
          .join("\n")}`,
      ).toEqual([]);
    });

    it(`interpolation placeholder tokens match between en.ts and ${file}`, () => {
      const mismatches: { key: string; enTokens: string[]; locTokens: string[] }[] = [];

      for (const key of Object.keys(flatEn)) {
        if (key in flatLoc) {
          const enTokens = extractPlaceholders(flatEn[key]);
          const locTokens = extractPlaceholders(flatLoc[key]);
          if (enTokens.join(",") !== locTokens.join(",")) {
            mismatches.push({ key, enTokens, locTokens });
          }
        }
      }

      expect(
        mismatches,
        `Interpolation placeholders mismatch between en.ts and ${file}:\n${mismatches
          .map(
            (m) =>
              `  - ${m.key}: en has [${m.enTokens.join(", ")}], ${name} has [${m.locTokens.join(", ")}]`,
          )
          .join("\n")}`,
      ).toEqual([]);
    });
  },
);

describe.each([
  { name: "English (US)", tag: "en-US", file: "en-US.ts", messages: enUS },
  { name: "English (UK)", tag: "en-GB", file: "en-GB.ts", messages: enGB },
])("Overlay locale: $name", ({ tag, file, messages }) => {
  const flatEn = flatten(en);
  const flatLoc = flatten(messages);

  it(`${file} only overrides keys that exist in en.ts`, () => {
    expect(Object.keys(flatLoc).filter((key) => !(key in flatEn))).toEqual([]);
  });

  it(`${file} only carries strings that differ from en.ts`, () => {
    expect(Object.keys(flatLoc).filter((key) => flatLoc[key] === flatEn[key])).toEqual([]);
  });

  it(`${file} keeps the same {placeholder} tokens as en.ts`, () => {
    const mismatches = Object.keys(flatLoc).filter(
      (key) =>
        extractPlaceholders(flatLoc[key]).join(",") !==
        extractPlaceholders(flatEn[key] ?? "").join(","),
    );
    expect(mismatches).toEqual([]);
  });

  it("falls back to the Canadian English base", () => {
    const def = (LOCALES as readonly { tag: string; fallback?: string }[]).find(
      (l) => l.tag === tag,
    );
    expect(def?.fallback).toBe(BASE_LOCALE);
  });
});

describe("English (US) spelling completeness", () => {
  it("overrides every Canadian/British spelling (favour*, colour*, cancelled) from en.ts", () => {
    const flatEn = flatten(en);
    const flatUs = flatten(enUS);
    const canadianPattern = /\b(favour\w*|colour\w*|cancelled)\b/i;

    const unoverridden = Object.entries(flatEn)
      .filter(([, value]) => canadianPattern.test(value))
      .map(([key]) => ({ key, resolved: flatUs[key] ?? flatEn[key] }))
      .filter(({ resolved }) => canadianPattern.test(resolved));

    expect(unoverridden).toEqual([]);
  });
});

describe.each([{ name: "English", tag: "en-CA", file: "en.ts", messages: en }, ...CATALOGS])(
  "Plural forms: $name",
  ({ tag, file, messages }) => {
    const enPlurals = collectPlurals(en);
    const locPlurals = collectPlurals(messages);

    it(`${file} counts exactly the same keys as en.ts, as plural objects`, () => {
      expect(Object.keys(locPlurals).sort()).toEqual(Object.keys(enPlurals).sort());
    });

    it(`${file} supplies every plural category ${tag} uses, and no unknown ones`, () => {
      const required = requiredCategories(tag);
      const allowed = new Set(new Intl.PluralRules(tag).resolvedOptions().pluralCategories);
      const problems: string[] = [];
      for (const [key, forms] of Object.entries(locPlurals)) {
        const have = new Set(Object.keys(forms));
        for (const c of required) if (!have.has(c)) problems.push(`${key}: missing "${c}"`);
        for (const c of have)
          if (!allowed.has(c as Intl.LDMLPluralRule) && c !== "other")
            problems.push(`${key}: "${c}" is not a ${tag} plural category`);
      }
      expect(problems).toEqual([]);
    });

    it(`every ${file} plural form carries the same {placeholder} tokens as the English other form`, () => {
      const mismatches: string[] = [];
      for (const [key, forms] of Object.entries(locPlurals)) {
        const expected = extractPlaceholders(enPlurals[key]?.other ?? "").join(",");
        for (const [category, text] of Object.entries(forms)) {
          if (extractPlaceholders(text).join(",") !== expected)
            mismatches.push(`${key}.${category}`);
        }
      }
      expect(mismatches).toEqual([]);
    });
  },
);

/** Visits every string leaf in a locale catalog, including plural category forms. */
function walkStrings(
  node: unknown,
  visit: (path: string, value: string) => void,
  prefix = "",
): void {
  if (typeof node === "string") {
    visit(prefix, node);
  } else if (node && typeof node === "object") {
    for (const [key, value] of Object.entries(node)) {
      walkStrings(value, visit, prefix ? `${prefix}.${key}` : key);
    }
  }
}

describe("Ellipsis character", () => {
  // UI_CONVENTIONS: user-visible text uses "…" (U+2026), never three ASCII periods.
  it.each([
    { file: "en.ts", messages: en },
    { file: "en-GB.ts", messages: enGB },
    { file: "en-US.ts", messages: enUS },
    ...CATALOGS,
  ])("$file has no '...' in any string, plural forms included", ({ messages }) => {
    const offenders: string[] = [];
    walkStrings(messages, (path, value) => {
      if (value.includes("...")) offenders.push(`${path}: ${value}`);
    });
    expect(offenders).toEqual([]);
  });
});

describe("Locale validation helper functions", () => {
  it("flatten flattens nested objects into dotted key paths", () => {
    const input = {
      section: {
        title: "Hello",
        nested: {
          deep: "World",
        },
      },
    };
    expect(flatten(input)).toEqual({
      "section.title": "Hello",
      "section.nested.deep": "World",
    });
  });

  it("extractPlaceholders extracts sorted placeholder names", () => {
    expect(extractPlaceholders("Hello {name}, you have {count} messages from {name}!")).toEqual([
      "{count}",
      "{name}",
      "{name}",
    ]);
    expect(extractPlaceholders("Plain string without variables")).toEqual([]);
  });
});

describe("Locale registry", () => {
  it("lists the base locale and has unique BCP 47 tags", () => {
    const tags = LOCALES.map((l) => l.tag);
    expect(tags).toContain(BASE_LOCALE);
    expect(new Set(tags).size).toBe(tags.length);
    for (const tag of tags) {
      expect(() => new Intl.Locale(tag)).not.toThrow();
    }
  });

  it("every declared fallback names a registered locale", () => {
    const tags = new Set<string>(LOCALES.map((l) => l.tag));
    for (const def of LOCALES as readonly { tag: string; fallback?: string }[]) {
      if (def.fallback) expect(tags.has(def.fallback), `${def.tag} -> ${def.fallback}`).toBe(true);
    }
  });

  it("isLocale accepts only registered tags", () => {
    expect(isLocale("fr-CA")).toBe(true);
    expect(isLocale("fr")).toBe(true);
    expect(isLocale("fr-FR")).toBe(false);
    expect(isLocale(undefined)).toBe(false);
  });

  it("maps pre-registry values to tags", () => {
    expect(legacyLanguageToLocale("en")).toBe("en-CA");
    expect(legacyLanguageToLocale("fr")).toBe("fr-CA");
    expect(legacyLanguageToLocale("de")).toBeNull();
  });

  it("catalogChain falls back to base before load, loads on demand, and tolerates unknown tags", async () => {
    expect(catalogChain("en-CA")).toEqual([en]);
    expect(catalogChain("zz")).toEqual([en]);
    // Before dynamic load completes, a non-base locale degrades gracefully to [en].
    expect(catalogChain("fr-CA")).toEqual([en]);

    await Promise.all(["fr-CA", "en-US", "en-GB", "zz"].map((tag) => ensureLocaleCatalogs(tag)));

    expect(catalogChain("fr-CA")).toEqual([fr, en]);
    expect(catalogChain("en-US")).toEqual([enUS, en]);
    expect(catalogChain("en-GB")).toEqual([enGB, en]);
    expect(catalogChain("zz")).toEqual([en]);
  });

  it("ensureLocaleCatalogs deduplicates concurrent loads for the same locale", async () => {
    await Promise.all([ensureLocaleCatalogs("uk"), ensureLocaleCatalogs("uk")]);
    expect(catalogChain("uk")).toEqual([uk, en]);
  });

  it("labels locales in their own language", () => {
    expect(localeLabel("en-CA")).toBe("English (Canada)");
    expect(localeLabel("fr-CA")).toBe("Français (Canada)");
    expect(localeLabel("fr")).toBe("Français");
    expect(localeLabel("en-US")).toBe("English (United States)");
    expect(localeLabel("en-GB")).toBe("English (United Kingdom)");
    expect(localeLabel("pt-BR")).toBe("Português (Brasil)");
    expect(localeLabel("hi")).toBe("हिन्दी");
    expect(localeLabel("zh-Hans")).toBe("中文（简体）");
    expect(localeLabel("ar")).toBe("العربية");
  });

  it("reports RTL direction for Arabic and LTR for all other shipped locales", () => {
    expect(localeDir("ar")).toBe("rtl");
    expect(localeDir("en-CA")).toBe("ltr");
    expect(localeDir("pt-BR")).toBe("ltr");
    expect(localeDir("hi")).toBe("ltr");
    expect(localeDir("zh-Hans")).toBe("ltr");
    expect(localeDir("zz")).toBe("ltr");
  });
});

describe("Locale picker groups", () => {
  it("pins English (Canada) and Français (Canada) first", () => {
    const { pinned } = localePickerGroups();
    expect(pinned).toEqual(["en-CA", "fr-CA"]);
  });

  it("lists every registered locale exactly once", () => {
    const { pinned, rest } = localePickerGroups();
    expect([...pinned, ...rest].sort()).toEqual(LOCALES.map((l) => l.tag).sort());
  });
});

const guideScript: string = Object.values(
  import.meta.glob("/docs/user-guide/guide.js", { query: "?raw", import: "default", eager: true }),
)[0] as string;

describe("Manual language", () => {
  it("maps a UI locale to its guide by base language, and to English when there is none", () => {
    expect(manualLanguageForLocale("fr-CA")).toBe("FR");
    expect(manualLanguageForLocale("fr-FR")).toBe("FR");
    expect(manualLanguageForLocale("es")).toBe("ES");
    expect(manualLanguageForLocale("de")).toBe("DE");
    expect(manualLanguageForLocale("uk")).toBe("UK");
    expect(manualLanguageForLocale("pt-BR")).toBe("PT");
    expect(manualLanguageForLocale("hi")).toBe("HI");
    expect(manualLanguageForLocale("zh-Hans")).toBe("ZH");
    expect(manualLanguageForLocale("ar")).toBe("AR");
    expect(manualLanguageForLocale("en-GB")).toBe("EN");
    expect(manualLanguageForLocale("ja")).toBe("EN");
  });

  it("ships a guide for every registered locale", () => {
    // A locale added without a guide would silently show the English manual.
    const guides = import.meta.glob("/docs/user-guide/luminous-user-guide-*.html", {
      query: "?raw",
      import: "default",
    });
    // The guide files, MANUAL_LANGUAGES and guide.js's lightbox labels must name the same languages.
    const onDisk = Object.keys(guides).map((f) => f.match(/luminous-user-guide-(\w+)\.html$/)![1]);
    expect([...MANUAL_LANGUAGES].sort()).toEqual(onDisk.sort());
    for (const code of MANUAL_LANGUAGES) {
      expect(
        guideScript.includes(`${code.toLowerCase()}: { fit:`),
        `guide.js has no labels for ${code}`,
      ).toBe(true);
    }
    for (const { tag } of LOCALES) {
      const code = manualLanguageForLocale(tag);
      expect(
        guides[`/docs/user-guide/luminous-user-guide-${code}.html`],
        `${tag} -> ${code}`,
      ).toBeDefined();
      if (tag.split("-")[0] !== "en") expect(code, `${tag} has no guide of its own`).not.toBe("EN");
    }
    // Primary regional variants precede secondary ones so bare fallback and guide derivation pick en-CA/fr-CA.
    const tags = LOCALES.map((l) => l.tag);
    expect(tags.indexOf("en-CA")).toBeLessThan(tags.indexOf("en-GB"));
    expect(tags.indexOf("en-CA")).toBeLessThan(tags.indexOf("en-US"));
    expect(tags.indexOf("fr-CA")).toBeLessThan(tags.indexOf("fr"));
  });
});

describe("Inline-fallback keys", () => {
  it("every i18n.t call with an inline English fallback names a key that exists in en.ts", () => {
    // A key that is only in the call site's fallback can never be translated.
    const sources = import.meta.glob(
      ["/src/**/*.svelte", "/src/**/*.ts", "!/src/**/*.test.ts", "!/src/lib/locales/**"],
      {
        query: "?raw",
        import: "default",
        eager: true,
      },
    ) as Record<string, string>;
    const flatEn = flatten(en);
    const missing: string[] = [];
    for (const [file, text] of Object.entries(sources)) {
      for (const m of text.matchAll(
        /i18n\.t\(\s*["'`]([\w.-]+)["'`]\s*,\s*\{[^}]*\}\s*,\s*["'`]/g,
      )) {
        if (!(m[1] in flatEn)) missing.push(`${file}: ${m[1]}`);
      }
    }
    expect(
      missing,
      `Keys used with an inline fallback but missing from en.ts:\n${missing.join("\n")}`,
    ).toEqual([]);
  });
});

describe("Device sync preview reasons", () => {
  it("every sync source kind has an English unchecked reason (#2536)", () => {
    const flatEn = flatten(en);
    const missing = Object.values(UNCHECKED_REASON_KEYS).filter((key) => !flatEn[key]);
    expect(missing).toEqual([]);
  });
});

// Proper nouns, brand names, OS terms, and keyboard keys that legitimately stay capitalized mid-sentence.
const SENTENCE_CASE_PROPER_WORDS = new Set([
  "Luminous",
  "MusicBrainz",
  "ListenBrainz",
  "CritiqueBrainz",
  "Discogs",
  "AllMusic",
  "IMDb",
  "Wikidata",
  "Wikipedia",
  "Bandcamp",
  "Redbubble",
  "Genius",
  "Musixmatch",
  "Audacious",
  "Elisa",
  "KDE",
  "MusicBee",
  "Ko-fi",
  "Shareware", // the old software category, capitalised as on the landing page
  "GitHub",
  "Reddit",
  "Nextcloud",
  "Navidrome",
  "Gonic",
  "Airsonic",
  "OpenSubsonic",
  "Picard",
  "FFmpeg",
  "Discord",
  "AutoEq",
  "EqualizerAPO",
  "ParametricEq",
  "iTunes",
  "WebDAV",
  "Subsonic",
  "ReplayGain",
  "Camelot",
  "Sabrina",
  "Mothman",
  "Windows",
  "Linux",
  "macOS",
  "Android",
  "iOS",
  "Finder",
  "AppImage",
  "Debian",
  "Snap",
  "Microsoft",
  "Store",
  "Trash",
  "Internet",
  "Markdown",
  "Eric",
  "Soltys",
  "Kootenays",
  "Canada",
  "Nicole",
  "Brooke",
  "Rachel",
  "English",
  "Français",
  "MIT",
  "Ctrl",
  "Shift",
  "Alt",
  "Cmd",
  "Esc",
  "Enter",
  "Delete",
  "I",
]);

const SENTENCE_CASE_PROPER_PHRASES = [
  "Last.fm",
  "fanart.tv",
  "picard.musicbrainz.org",
  "e.g.",
  "i.e.",
  ".exe",
  ".msi",
  ".deb",
  ".rpm",
  ".m3u",
  "File Explorer",
  "View in Files",
  "Windows Default Apps",
  "Default Apps",
  "GitHub Releases",
  "Discord Rich Presence",
  "Rich Presence",
  "MusicBrainz Picard",
  "Strawberry Music Player",
  "Sound Check",
  "Radio Browser",
  "Microsoft Store",
  "Equalizer APO",
  "Page Up",
  "Page Down",
  "Up/Down",
  "Hi-Res",
  "Live at the Marquee",
  "Beatles, The",
  "Groove Salad",
  "Folk Metal in Canada",
  "Emerald Coast",
  "My Nextcloud",
  "Home NAS",
  "Radio Downloads",
  "Various Artists",
];

// Keys whose strings are config syntax, dedications, theme proper names, or sample paths rather than UI labels.
const SENTENCE_CASE_EXEMPT_KEYS = new Set([
  "equalizer.importPlaceholder",
  "equalizer.importErrorUnsupportedLine",
  "equalizer.importErrorMalformed",
  "settings.aboutAppName",
  "settings.aboutDedication",
  "settings.aboutLicense",
  "settings.aboutLicenseSubtitle",
  "themes.ruby-red",
  "themes.nordic-blue",
  "themes.retro-amber",
  "themes.terminal-green",
  "themes.dynamic-artwork",
  "themes.sabrina",
  "visualizers.salmonRunScoreboard",
  "organizer.outlineYearAlbum",
  "organizer.outlineAlbumYear",
  "organizer.chipOptionalTrack",
  "organizer.chipOptionalTrackDot",
  "picard.customPathPlaceholder",
  "picard.customPathPlaceholderLinux",
  "ffmpeg.customPathPlaceholder",
  "ffmpeg.customPathPlaceholderLinux",
  "settings.webdavUrlPlaceholder",
  "listenbrainz.critiquebrainzUserPlaceholder",
]);

function isAcronymOrCode(word: string): boolean {
  if (/^[A-Z0-9][A-Z0-9.+:/-]*$/.test(word) && /[A-Z]/.test(word)) return true;
  if (/^(kHz|dB|Hz|mHz|iOS|macOS)$/i.test(word)) return true;
  return false;
}

// Auto-playlist, mix, and population-mode suffix titles use Title Case so they match
// Title Case library metadata (genres, decades, countries, languages) when composed.
const TITLE_CASE_PLAYLIST_KEYS = new Set([
  "home.dailyMixName",
  "home.onRepeatTitle",
  "home.rewindTitle",
  "playlists.autoFavourites",
  "playlists.autoRecentlyAdded",
  "playlists.autoMostPlayed",
  "playlists.autoHistory",
  "playlists.autoMissingMetadata",
  "playlists.autoMissingMusicBrainz",
  "playlists.populationModeDeepCuts",
  "playlists.daypartAutoPlaylist",
  "playlists.daypartMorning",
  "playlists.daypartAfternoon",
  "playlists.daypartEvening",
  "playlists.daypartLateNight",
  "playlists.bpmSlow",
  "playlists.bpmDownTempo",
  "playlists.bpmMidTempo",
  "playlists.bpmUptempo",
  "playlists.bpmHighEnergy",
  "playlists.bpmExtreme",
]);

function findPlaylistTitleCaseViolations(input: string): string[] {
  const cleaned = input.replace(/\{[^}]+\}/g, "");
  const violations: string[] = [];
  for (const token of cleaned.split(/\s+/).filter(Boolean)) {
    for (const part of token.split("-").filter(Boolean)) {
      if (!/^[A-Z]/.test(part)) {
        violations.push(token);
        break;
      }
    }
  }
  return violations;
}

/** Returns any mid-sentence Title Case words that violate sentence-case UI conventions. */
function findTitleCaseViolations(input: string, keyPath: string): string[] {
  if (SENTENCE_CASE_EXEMPT_KEYS.has(keyPath) || TITLE_CASE_PLAYLIST_KEYS.has(keyPath)) return [];
  if (/^https?:\/\//.test(input) || /^[A-Z]:\\/.test(input) || input.startsWith("/")) return [];

  let text = input;
  for (let idx = 0; idx < SENTENCE_CASE_PROPER_PHRASES.length; idx++) {
    text = text.split(SENTENCE_CASE_PROPER_PHRASES[idx]).join(`__PROP_${idx}__`);
  }
  text = text.replace(/\{[^}]+\}/g, "__PH__");

  const violations: string[] = [];
  let isStartOfSentence = true;
  let i = 0;

  while (i < text.length) {
    const tokenMatch = text.slice(i).match(/^__(PROP_\d+|PH)__/);
    if (tokenMatch) {
      i += tokenMatch[0].length;
      isStartOfSentence = false;
      continue;
    }

    const wordMatch = text.slice(i).match(/^[A-Za-z][A-Za-z0-9'-]*/);
    if (wordMatch) {
      const word = wordMatch[0];
      const end = i + word.length;
      if (!SENTENCE_CASE_PROPER_WORDS.has(word) && !isAcronymOrCode(word)) {
        const parts = word.split("-");
        const startIdx = isStartOfSentence ? 1 : 0;
        const hasDisallowedCap = parts
          .slice(startIdx)
          .some((p) => /^[A-Z][a-z]+$/.test(p) && !SENTENCE_CASE_PROPER_WORDS.has(p));
        if (hasDisallowedCap) violations.push(word);
      }
      isStartOfSentence = false;
      i = end;
      continue;
    }

    const ch = text[i];
    if (ch === "." || ch === "!" || ch === "?" || ch === "\n") {
      isStartOfSentence = true;
    } else if (
      ch === ":" &&
      // A short leading label prefix like "Sort: " or "Status: " starts a new clause.
      text.slice(0, i + 1).match(/(?:^|\n)[A-Z][a-z]+(?:\s+[a-z]+){0,2}:$/)
    ) {
      isStartOfSentence = true;
    }
    i++;
  }

  return violations;
}

describe("Sentence case", () => {
  // UI_CONVENTIONS: English UI labels, buttons, tooltips, and menu items use sentence case.
  it.each([
    { file: "en.ts", messages: en },
    { file: "en-GB.ts", messages: enGB },
    { file: "en-US.ts", messages: enUS },
  ])("$file uses sentence case for all strings (plural forms included)", ({ messages }) => {
    const offenders: string[] = [];
    walkStrings(messages, (path, value) => {
      const bad = findTitleCaseViolations(value, path);
      if (bad.length > 0) offenders.push(`${path} [${bad.join(", ")}]: ${value}`);
    });
    expect(offenders).toEqual([]);
  });

  it("every exempt key still exists in en.ts", () => {
    const flatEn = flatten(en);
    const stale = [...SENTENCE_CASE_EXEMPT_KEYS, ...TITLE_CASE_PLAYLIST_KEYS].filter(
      (k) => !(k in flatEn),
    );
    expect(stale).toEqual([]);
  });

  it.each([
    { file: "en.ts", messages: en },
    { file: "en-GB.ts", messages: enGB },
    { file: "en-US.ts", messages: enUS },
  ])("$file uses Title Case for auto-playlist and mix titles (#2806)", ({ messages }) => {
    const flat = flatten(messages);
    const offenders: string[] = [];
    for (const key of TITLE_CASE_PLAYLIST_KEYS) {
      const value = flat[key];
      if (value === undefined) continue;
      const bad = findPlaylistTitleCaseViolations(value);
      if (bad.length > 0) offenders.push(`${key} [${bad.join(", ")}]: ${value}`);
    }
    expect(offenders).toEqual([]);
  });
});

describe("User guide sentence case", () => {
  it("English user guide headings and sidebar links use sentence case (#2791)", () => {
    const enGuide = Object.values(
      import.meta.glob("/docs/user-guide/luminous-user-guide-EN.html", {
        query: "?raw",
        import: "default",
        eager: true,
      }),
    )[0] as string;
    // Proper nouns and acronyms that legitimately keep uppercase mid-heading.
    const allowedUppercase = new Set([
      "UI",
      "BPM",
      "Microsoft",
      "OneDrive",
      "Store",
      "ASIO",
      "WASAPI",
      "ALSA",
      // The product, its Automix feature and the ReplayGain and EBU loudness standards, named in the explanation pages.
      "Luminous",
      "Automix",
      "ReplayGain",
      "EBU",
    ]);
    const decode = (raw: string) =>
      raw
        .replace(/<[^>]+>/g, "")
        .replaceAll("&amp;", "&")
        .replace(/\s+/g, " ")
        .trim();

    const headingsAndNavLabels: string[] = [];
    for (const m of enGuide.matchAll(/<h([1-4])\b[^>]*>([\s\S]*?)<\/h\1>/g)) {
      headingsAndNavLabels.push(decode(m[2]));
    }
    const navMatch = enGuide.match(/<nav\b[^>]*>([\s\S]*?)<\/nav>/);
    expect(navMatch, "sidebar <nav> not found").not.toBeNull();
    for (const m of navMatch![1].matchAll(/<a href="#[^"]+">[\s\S]*?<\/span>([\s\S]*?)<\/a>/g)) {
      headingsAndNavLabels.push(decode(m[1]));
    }
    expect(headingsAndNavLabels.length).toBeGreaterThan(0);

    const violations: string[] = [];
    for (const text of headingsAndNavLabels) {
      // The sidebars' title is fixed by VOICE.md in luminous-posts.
      if (text === "Tech Info") continue;
      const words = text.replace(/[()]/g, " ").split(/\s+/).filter(Boolean);
      for (let i = 1; i < words.length; i++) {
        const w = words[i];
        if (/^[A-Z]/.test(w) && !allowedUppercase.has(w)) {
          violations.push(`"${text}" (unexpected uppercase "${w}")`);
        }
      }
    }
    expect(violations).toEqual([]);
  });
});

describe("English error voice", () => {
  it('says "Couldn\'t", never "Failed to", "Could not" or "Unable to"', () => {
    const offenders: string[] = [];
    const walk = (node: unknown, path: string) => {
      if (typeof node === "string") {
        if (/failed to|could not|unable to/i.test(node)) offenders.push(`${path}: ${node}`);
      } else if (node && typeof node === "object") {
        for (const [key, child] of Object.entries(node)) walk(child, `${path}.${key}`);
      }
    };
    walk(en, "en");
    expect(offenders).toEqual([]);
  });
});
