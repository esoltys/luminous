<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import {
    LYRIC_LINE_BUTTON,
    LYRIC_LINE_IDLE,
    LYRIC_WORD_SUNG,
    LYRIC_WORD_UNSUNG,
  } from "../utils/lyricsStyle";
  import InstrumentalBreakDots from "./InstrumentalBreakDots.svelte";
  import { centerInScroller } from "../utils/scrollCenter";
  import { playerStore } from "../stores/player.svelte";
  import {
    FileTextIcon as FileText,
    PencilSimpleIcon as Edit3,
    FloppyDiskIcon as Save,
    ArrowsClockwiseIcon as RefreshCw,
    MusicNotesIcon as Music2,
    SubtitlesIcon as Lyrics,
    ProhibitIcon as Prohibit,
    ShareNetworkIcon as Share,
  } from "phosphor-svelte";
  import ShareModal, { type ShareEntity } from "./ShareModal.svelte";
  import { shareableLyrics } from "../utils/lyricsShare";
  import X from "./XIcon.svelte";
  import LoadingSpinner from "./LoadingSpinner.svelte";
  import Button from "./Button.svelte";
  import HelpTip from "./HelpTip.svelte";
  import Textarea from "./Textarea.svelte";
  import { i18n, formatNumber } from "../stores/i18n.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { rememberScroll } from "../utils/scrollMemory";
  import { parseLrc } from "../utils/lrc";
  import { type LyricsPayload, type LyricsSource, isOnlineLyricsSource } from "../types";

  let lyricsText = $state("");
  let lyricsSource = $state<LyricsSource | null>(null);
  let userOffsetMs = $state(0);
  let isLoading = $state(false);
  let errorMsg = $state("");
  let isEditing = $state(false);
  let editText = $state("");
  let containerEl = $state<HTMLDivElement | null>(null);

  // Locale-aware so French reads "+0,5 s"; "always" signs the nudge buttons, "exceptZero" the value.
  function formatOffset(ms: number, signDisplay: "always" | "exceptZero") {
    const seconds = formatNumber(ms / 1000, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
      signDisplay,
    });
    return i18n.t("lyrics.offsetSeconds", { seconds });
  }

  let parsed = $derived(parseLrc(lyricsText, userOffsetMs));
  let parsedLines = $derived(parsed.lines);
  let isSynced = $derived(parsedLines.length > 0);
  let currentMs = $derived(playerStore.positionNanosec / 1_000_000);

  let activeLineIndex = $derived.by(() => {
    if (!isSynced || parsedLines.length === 0) return -1;

    let matchIdx = -1;
    for (let i = 0; i < parsedLines.length; i++) {
      if (currentMs >= parsedLines[i].timeMs) {
        matchIdx = i;
      } else {
        break;
      }
    }

    // Log every 5 seconds or on line index changes to avoid console flooding
    if (matchIdx !== -1 && (matchIdx % 5 === 0 || currentMs % 5000 < 250)) {
      console.log(
        `[LyricsView] Position: ${Math.round(currentMs)}ms, Active index: ${matchIdx}, Text: "${parsedLines[matchIdx]?.text}"`,
      );
    }
    return matchIdx;
  });

  // The share dialog gets a snapshot of the lines, starting on the one being sung.
  let shareEntity = $state<ShareEntity | null>(null);
  let canShare = $derived(!!lyricsText && shareableLyrics(lyricsText).lines.length > 0);

  function openShare() {
    const song = playerStore.currentSong;
    if (!song) return;
    const { lines, startIndex } = shareableLyrics(lyricsText, currentMs, userOffsetMs);
    shareEntity = { kind: "lyrics", song, lines, startIndex };
  }

  let sourceBadgeInfo = $derived.by(() => {
    if (!lyricsSource || !lyricsText) return null;
    switch (lyricsSource) {
      case "embedded":
        return {
          label: i18n.t("lyrics.sourceEmbedded", {}, "Embedded"),
          tip: i18n.t("lyrics.sourceEmbeddedTip", {}, "Loaded from audio file metadata tags"),
        };
      case "sidecar":
        return {
          label: i18n.t("lyrics.sourceSidecar", {}, "Sidecar"),
          tip: i18n.t(
            "lyrics.sourceSidecarTip",
            {},
            "Loaded from a local .lrc, .vtt, or .srt file",
          ),
        };
      case "lrclib":
        return {
          label: "LRCLIB",
          tip: i18n.t("lyrics.sourceOnlineTip", { provider: "LRCLIB" }, "Downloaded from LRCLIB"),
        };
      case "netease":
        return {
          label: "NetEase",
          tip: i18n.t("lyrics.sourceOnlineTip", { provider: "NetEase" }, "Downloaded from NetEase"),
        };
      case "lyrics_ovh":
        return {
          label: "Lyrics.ovh",
          tip: i18n.t(
            "lyrics.sourceOnlineTip",
            { provider: "Lyrics.ovh" },
            "Downloaded from Lyrics.ovh",
          ),
        };
      case "manual":
        return {
          label: i18n.t("lyrics.sourceManual", {}, "Manual"),
          tip: i18n.t("lyrics.sourceManualTip", {}, "Custom lyrics saved locally"),
        };
      case "unknown":
      default:
        return {
          label: i18n.t("lyrics.sourceCached", {}, "Cached"),
          tip: i18n.t("lyrics.sourceCachedTip", {}, "Stored in local library database"),
        };
    }
  });

  async function loadLyrics(songId: number | undefined, forceRefresh = false) {
    if (songId === undefined) {
      console.log("[LyricsView] loadLyrics: no songId provided");
      lyricsText = "";
      lyricsSource = null;
      errorMsg = "";
      return;
    }

    if (playerStore.currentSong?.is_instrumental) {
      console.log("[LyricsView] loadLyrics: track is instrumental, skipping fetch");
      lyricsText = "";
      lyricsSource = null;
      errorMsg = "";
      return;
    }

    console.log(
      `[LyricsView] loadLyrics: fetching lyrics for songId: ${songId}, forceRefresh: ${forceRefresh}`,
    );
    isLoading = true;
    errorMsg = "";
    isEditing = false;

    try {
      const payload = await invoke<LyricsPayload | string>("get_lyrics", { songId, forceRefresh });
      const lyrics = typeof payload === "string" ? payload : payload.text;
      const source = typeof payload === "string" ? "unknown" : payload.source;
      console.log(
        `[LyricsView] get_lyrics returned lyrics of length: ${lyrics?.length || 0}, source: ${source}`,
      );
      lyricsText = lyrics;
      lyricsSource = source;

      // Keep the shared player store in sync so other views (e.g. the Now
      // Playing detail panel's Lyrics status) reflect a freshly downloaded
      // or refetched lyric immediately, not just after the next track change.
      if (playerStore.currentSong && playerStore.currentSong.id === songId) {
        playerStore.currentSong.lyrics = lyrics;
        playerStore.currentSong.lyrics_source = source;
      }

      let cleanEditText = lyrics;
      if (cleanEditText.startsWith("[synced:false]\n")) {
        cleanEditText = cleanEditText.substring("[synced:false]\n".length);
      } else if (cleanEditText.startsWith("[synced:false]")) {
        cleanEditText = cleanEditText.substring("[synced:false]".length);
      }
      editText = cleanEditText;
    } catch (e: any) {
      console.error("[LyricsView] Failed to load lyrics:", e);
      const errStr = e.toString();
      const errStrLower = errStr.toLowerCase();
      if (errStrLower.includes("instrumental")) {
        if (playerStore.currentSong && playerStore.currentSong.id === songId) {
          playerStore.currentSong.is_instrumental = true;
        }
        errorMsg = "";
      } else if (errStrLower.startsWith("offline:")) {
        // Online lookup is switched off (#1398); only saved lyrics are available.
        errorMsg = i18n.t("lyrics.offlineNoLyrics");
      } else if (errStrLower.includes("no lyrics found on any online provider")) {
        // Known backend error (src-tauri/src/lyrics.rs) — surface the translated
        // message instead of the raw Rust error string.
        errorMsg = i18n.t("lyrics.noOnlineResults");
      } else if (errStrLower.includes("insufficient song metadata")) {
        errorMsg = i18n.t("lyrics.insufficientMetadata");
      } else {
        errorMsg = errStr;
      }
      lyricsText = "";
      lyricsSource = null;
      editText = "";
    } finally {
      isLoading = false;
    }
  }

  async function toggleInstrumental(isInstrumental: boolean) {
    if (!playerStore.currentSong) return;
    const songId = playerStore.currentSong.id;
    try {
      console.log(`[LyricsView] Setting instrumental=${isInstrumental} for songId: ${songId}`);
      await invoke("set_instrumental", { songId, isInstrumental });
      playerStore.currentSong.is_instrumental = isInstrumental;
      if (isInstrumental) {
        lyricsText = "";
        lyricsSource = null;
        errorMsg = "";
      } else {
        await loadLyrics(songId, true);
      }
    } catch (e: any) {
      console.error("[LyricsView] Failed to toggle instrumental status:", e);
      toastStore.show(
        i18n.t("lyrics.saveFailedPrefix", {}, "Failed to save: ") + e.toString(),
        "error",
      );
    }
  }

  async function saveManualLyrics() {
    if (!playerStore.currentSong) return;
    try {
      console.log(`[LyricsView] Manually saving lyrics for songId: ${playerStore.currentSong.id}`);
      await invoke("save_lyrics", { songId: playerStore.currentSong.id, lyrics: editText });
      lyricsText = editText;
      lyricsSource = "manual";
      playerStore.currentSong.lyrics = editText;
      playerStore.currentSong.lyrics_source = "manual";
      if (playerStore.currentSong.is_instrumental) {
        await invoke("set_instrumental", {
          songId: playerStore.currentSong.id,
          isInstrumental: false,
        });
        playerStore.currentSong.is_instrumental = false;
      }
      isEditing = false;
    } catch (e: any) {
      console.error("[LyricsView] Failed to save lyrics manually:", e);
      toastStore.show(i18n.t("lyrics.saveFailedPrefix") + e.toString(), "error");
    }
  }

  let isRejecting = $state(false);
  let isOnlineSource = $derived(isOnlineLyricsSource(lyricsSource));

  async function rejectMatch() {
    if (!playerStore.currentSong) return;
    const songId = playerStore.currentSong.id;
    isRejecting = true;
    try {
      console.log(`[LyricsView] Rejecting online lyrics for songId: ${songId}`);
      const nextPayload = await invoke<LyricsPayload | null>("reject_song_lyrics", { songId });
      if (nextPayload) {
        lyricsText = nextPayload.text;
        lyricsSource = nextPayload.source;
        if (playerStore.currentSong && playerStore.currentSong.id === songId) {
          playerStore.currentSong.lyrics = nextPayload.text;
          playerStore.currentSong.lyrics_source = nextPayload.source;
        }
      } else {
        lyricsText = "";
        lyricsSource = null;
        if (playerStore.currentSong && playerStore.currentSong.id === songId) {
          playerStore.currentSong.lyrics = undefined;
          playerStore.currentSong.lyrics_source = undefined;
        }
      }
      toastStore.show(i18n.t("lyrics.rejectMatchSuccess"), "success");
    } catch (e: any) {
      console.error("[LyricsView] Failed to reject lyrics match:", e);
      toastStore.show(e.toString(), "error");
    } finally {
      isRejecting = false;
    }
  }

  async function loadOffset(songId: number | undefined) {
    // Reset immediately so the previous song's offset never applies to this
    // one while the lookup is in flight.
    userOffsetMs = 0;
    if (songId === undefined) return;
    try {
      const offset = await invoke<number>("get_lyrics_offset", { songId });
      // Drop the result if the song changed while we were waiting.
      if (playerStore.currentSong?.id === songId) userOffsetMs = offset;
    } catch {
      // Keep the zero offset.
    }
  }

  async function adjustOffset(deltaMs: number) {
    if (!playerStore.currentSong) return;
    userOffsetMs += deltaMs;
    try {
      await invoke("set_lyrics_offset", {
        songId: playerStore.currentSong.id,
        offsetMs: userOffsetMs,
      });
    } catch (e) {
      console.error("[LyricsView] Failed to save lyrics offset:", e);
    }
  }

  async function resetOffset() {
    if (!playerStore.currentSong) return;
    userOffsetMs = 0;
    try {
      await invoke("set_lyrics_offset", {
        songId: playerStore.currentSong.id,
        offsetMs: 0,
      });
    } catch (e) {
      console.error("[LyricsView] Failed to reset lyrics offset:", e);
    }
  }

  function startEditing() {
    editText = lyricsText;
    isEditing = true;
  }

  $effect(() => {
    const id = playerStore.currentSong?.id;
    // Re-resolve when Online/Offline flips so a missing lyric can now be searched (#1398).
    const _online = prefs.onlineEnabled;
    console.log("[LyricsView] Song changed. Reloading lyrics for song ID:", id);
    loadLyrics(id);
    loadOffset(id);
  });

  // Whether we've already done the initial jump-to-active-line for the
  // currently loaded song — reset on song change so each song gets its own
  // initial jump.
  let didInitialScroll = false;
  $effect(() => {
    playerStore.currentSong?.id;
    didInitialScroll = false;
  });

  // Auto-scroll to active lyric line. The very first scroll after opening
  // this view (or switching songs) must be instant: `{@attach rememberScroll}` on
  // the container re-forces scrollTop back to its remembered value (0 for a
  // song viewed for the first time) for ~20 animation frames after mount,
  // and an animated "smooth" scroll loses that race — it gets nudged toward
  // the active line and then snapped back to the top every frame, leaving
  // the view stuck at scrollTop 0. An instant jump changes scrollTop
  // synchronously in one frame, which registers as a user scroll and
  // disables the remembered-position restore immediately. Later line-to-line
  // transitions during ongoing playback keep the smooth animation.
  $effect(() => {
    if (activeLineIndex !== -1 && containerEl && !isEditing) {
      const activeEl = containerEl.querySelector(`[data-index="${activeLineIndex}"]`);
      if (activeEl) {
        const behavior = didInitialScroll ? "smooth" : "auto";
        centerInScroller(containerEl, activeEl, behavior);
        didInitialScroll = true;
      }
    }
  });
</script>

<div
  class="flex-1 flex flex-col h-full bg-brand-main text-brand-text-primary select-none overflow-hidden relative"
>
  <div
    class="h-16 flex items-center justify-between gap-4 px-8 border-b border-brand-border acrylic-chrome [--surface-tint:var(--color-brand-main)] shrink-0"
  >
    <div class="flex items-center gap-3 min-w-0 flex-1">
      <Lyrics class="w-6 h-6 text-brand-accent-text shrink-0" />
      <div class="min-w-0">
        <h2
          class="text-sm font-bold truncate max-w-xs @3xl:max-w-md text-brand-text-primary py-0.5 leading-snug"
        >
          {playerStore.currentSongDisplayTitle}
        </h2>
        <p class="text-[10px] text-brand-text-secondary truncate max-w-xs @3xl:max-w-md">
          {playerStore.currentSong
            ? `${playerStore.currentSong.artist || i18n.t("collection.unknownArtist")} — ${playerStore.currentSong.album || i18n.t("collection.unknownAlbum")}`
            : i18n.t("lyrics.lyricsHelpText")}
        </p>
      </div>
    </div>

    {#if playerStore.currentSong}
      <div class="flex items-center gap-2 shrink-0">
        {#if playerStore.currentSong.is_instrumental}
          <Button onclick={() => toggleInstrumental(false)} variant="secondary" size="sm">
            <Music2 class="w-3.5 h-3.5" />
            {i18n.t("lyrics.unmarkInstrumental", {}, "Unmark instrumental")}
          </Button>
        {:else if !isEditing}
          {#if sourceBadgeInfo}
            <div
              class="flex items-center bg-brand-sidebar border border-brand-border rounded-lg px-2 py-1 text-xs text-brand-text-secondary gap-1.5 shadow-sm"
              id="lyrics-source-badge"
              data-testid="lyrics-source-badge"
            >
              <span
                class="text-[11px] font-medium text-brand-text-primary"
                id="lyrics-source-value"
              >
                {sourceBadgeInfo.label}
              </span>
              <HelpTip
                text={sourceBadgeInfo.tip}
                label={i18n.t("lyrics.sourceHelpLabel", {}, "Lyrics source")}
                describes="lyrics-source-value"
              />
            </div>
          {/if}
          {#if isSynced}
            <div
              class="flex items-center bg-brand-sidebar border border-brand-border rounded-lg px-2 py-1 text-xs text-brand-text-secondary gap-1.5 shadow-sm"
            >
              <button
                onclick={() => adjustOffset(-500)}
                class="hover:text-brand-text-primary px-1 font-mono font-bold transition-colors cursor-pointer"
                title={i18n.t("lyrics.offsetLater", {}, "Show lyrics 0.5 s later")}
                aria-label={i18n.t("lyrics.offsetLater", {}, "Show lyrics 0.5 s later")}
              >
                {formatOffset(-500, "always")}
              </button>
              <button
                onclick={resetOffset}
                class="text-[11px] font-mono px-1 hover:text-brand-accent-text transition-colors cursor-pointer {userOffsetMs !==
                0
                  ? 'text-brand-accent-text font-bold'
                  : 'text-brand-text-secondary'}"
                id="lyrics-offset-value"
              >
                {formatOffset(userOffsetMs, "exceptZero")}
              </button>
              <button
                onclick={() => adjustOffset(500)}
                class="hover:text-brand-text-primary px-1 font-mono font-bold transition-colors cursor-pointer"
                title={i18n.t("lyrics.offsetEarlier", {}, "Show lyrics 0.5 s earlier")}
                aria-label={i18n.t("lyrics.offsetEarlier", {}, "Show lyrics 0.5 s earlier")}
              >
                {formatOffset(500, "always")}
              </button>
              <HelpTip
                text={i18n.t("lyrics.offsetHelp")}
                label={i18n.t("lyrics.syncOffsetLabel", {}, "Sync offset")}
                describes="lyrics-offset-value"
              />
            </div>
          {/if}
          {#if prefs.onlineEnabled}
            <Button
              onclick={() => loadLyrics(playerStore.currentSong?.id, true)}
              variant="secondary"
              size="sm"
              title={i18n.t("lyrics.refetchTooltip", {}, "Refetch lyrics online")}
            >
              <RefreshCw class="w-3.5 h-3.5" />
              {i18n.t("lyrics.refetchBtn", {}, "Refetch")}
            </Button>
            {#if isOnlineSource}
              <Button
                onclick={rejectMatch}
                disabled={isRejecting}
                variant="secondary"
                size="sm"
                title={i18n.t(
                  "lyrics.rejectMatchTooltip",
                  {},
                  "Reject incorrect online lyrics and prevent this match in future",
                )}
              >
                <Prohibit class="w-3.5 h-3.5" />
                {i18n.t("lyrics.rejectMatch", {}, "Reject online lyrics")}
              </Button>
            {/if}
          {/if}
          {#if canShare}
            <Button
              onclick={openShare}
              variant="secondary"
              size="sm"
              title={i18n.t("shareModal.menuItem")}
              aria-label={i18n.t("shareModal.menuItem")}
            >
              <Share class="w-3.5 h-3.5" />
            </Button>
          {/if}
          <Button onclick={startEditing} variant="primary" size="sm">
            <Edit3 class="w-3.5 h-3.5" />
            {i18n.t("settings.editThemeShort")}
          </Button>
        {:else}
          <Button
            onclick={() => {
              isEditing = false;
            }}
            variant="secondary"
            size="sm"
          >
            <X class="w-3.5 h-3.5" />
            {i18n.t("settings.cancel")}
          </Button>
          <Button onclick={saveManualLyrics} variant="primary" size="sm">
            <Save class="w-3.5 h-3.5" />
            {i18n.t("tagEditor.saveBtnShort")}
          </Button>
        {/if}
      </div>
    {/if}
  </div>

  <div
    class="flex-1 overflow-y-auto scroll-layer px-6 py-12 pb-dock"
    bind:this={containerEl}
    {@attach rememberScroll("lyrics")}
  >
    {#if isLoading}
      <div class="w-full h-full flex flex-col items-center justify-center gap-3">
        <LoadingSpinner label={i18n.t("lyrics.fetching", {}, "Fetching lyrics...")} />
      </div>
    {:else if playerStore.currentSong?.is_instrumental}
      <div class="w-full h-full flex flex-col items-center justify-center gap-4 p-8 text-center">
        <div
          class="p-4 rounded-full bg-brand-sidebar border border-brand-border text-brand-accent-text shadow-inner"
        >
          <Music2 class="w-12 h-12 stroke-[1.5]" />
        </div>
        <div class="space-y-1 max-w-sm">
          <h3 class="text-base font-bold text-brand-text-primary">
            {i18n.t("lyrics.instrumentalTitle", {}, "Instrumental song")}
          </h3>
          <p class="text-xs text-brand-text-secondary">
            {i18n.t(
              "lyrics.instrumentalDesc",
              {},
              "This track is marked as instrumental. Online lyrics search is bypassed.",
            )}
          </p>
        </div>
      </div>
    {:else if isEditing}
      <div class="max-w-2xl mx-auto h-full flex flex-col gap-3">
        <label for="lyrics-editor" class="label-heading text-brand-text-secondary">
          {i18n.t("lyrics.editorLabel", {}, "Lyrics text (plain or LRC synced format)")}
        </label>
        <Textarea
          id="lyrics-editor"
          bind:value={editText}
          surface="sidebar"
          mono
          class="flex-1 p-4 h-[calc(100vh-280px)]"
          placeholder={i18n.t(
            "lyrics.editorPlaceholder",
            {},
            "Paste synced LRC or plain text lyrics here...",
          )}
        />
      </div>
    {:else if lyricsText}
      <div class="max-w-3xl mx-auto text-center">
        {#if isSynced}
          <div class="flex flex-col gap-6 @3xl:gap-8 pb-32">
            {#each parsedLines as line, idx}
              {const isActive = $derived(idx === activeLineIndex)}
              <p
                data-index={idx}
                dir="auto"
                class="text-xl @3xl:text-2xl font-bold transition-all duration-300 transform text-balance {isActive
                  ? 'text-brand-text-primary scale-105 filter drop-shadow-[0_0_8px_var(--color-brand-accent)] font-extrabold'
                  : LYRIC_LINE_IDLE}"
              >
                <button
                  type="button"
                  class={LYRIC_LINE_BUTTON}
                  onclick={() => playerStore.seek(line.timeMs * 1_000_000)}
                >
                  {#if isActive && line.words && line.words.length > 0}
                    {#each line.words as word}
                      {const isWordSung = $derived(currentMs >= word.timeMs)}
                      <span
                        class="inline-block whitespace-pre-wrap transition-all duration-150 {isWordSung
                          ? LYRIC_WORD_SUNG
                          : LYRIC_WORD_UNSUNG}"
                      >
                        {word.text}
                      </span>
                    {/each}
                  {:else if isActive && !line.text}
                    <InstrumentalBreakDots
                      {currentMs}
                      startMs={line.timeMs}
                      nextStartMs={parsedLines[idx + 1]?.timeMs}
                    />
                  {:else}
                    {line.text || "•••"}
                  {/if}
                </button>
              </p>
            {/each}
          </div>
        {:else}
          <div
            class="mb-8 inline-flex items-center gap-2 px-3 py-1.5 rounded-full chip-neutral text-[11px] font-semibold select-none shadow-sm"
          >
            <span class="w-1.5 h-1.5 rounded-full bg-brand-accent animate-pulse"></span>
            {i18n.t(
              "lyrics.plainTextNotice",
              {},
              "Synced lyrics not available. Showing plain text.",
            )}
          </div>
          <div
            dir="auto"
            class="whitespace-pre-line text-lg leading-relaxed text-brand-text-secondary select-text pb-20 font-medium font-sans text-pretty"
          >
            {lyricsText.startsWith("[synced:false]\n")
              ? lyricsText.substring("[synced:false]\n".length)
              : lyricsText.startsWith("[synced:false]")
                ? lyricsText.substring("[synced:false]".length)
                : lyricsText}
          </div>
        {/if}
      </div>
    {:else if errorMsg}
      <div class="w-full h-full flex flex-col items-center justify-center gap-3 p-8 text-center">
        <p class="text-sm font-semibold text-brand-text-primary">
          {i18n.t("lyrics.lyricsNotFound")}
        </p>
        <p class="text-xs text-brand-text-secondary max-w-sm">{errorMsg}</p>
        <div class="flex items-center gap-2 mt-2">
          {#if prefs.onlineEnabled}
            <Button
              onclick={() => loadLyrics(playerStore.currentSong?.id)}
              variant="secondary"
              size="sm"
            >
              {i18n.t("lyrics.retrySearch", {}, "Retry search")}
            </Button>
          {/if}
          {#if playerStore.currentSong}
            <Button onclick={() => toggleInstrumental(true)} variant="accent-soft" size="sm">
              {i18n.t("lyrics.markInstrumental", {}, "Mark as instrumental")}
            </Button>
          {/if}
        </div>
      </div>
    {:else}
      <div
        class="w-full h-full flex flex-col items-center justify-center gap-2 text-center text-brand-text-secondary"
      >
        <FileText class="w-12 h-12 stroke-[1] text-brand-text-secondary mb-2" />
        {#if playerStore.currentSong}
          <p class="text-sm font-semibold text-brand-text-secondary">
            {i18n.t("lyrics.lyricsNotFound")}
          </p>
          <p class="text-xs text-brand-text-secondary max-w-xs mt-1">
            {i18n.t("lyrics.lyricsHelpText")}
          </p>
          <Button
            onclick={() => toggleInstrumental(true)}
            variant="accent-soft"
            size="sm"
            class="mt-3"
          >
            {i18n.t("lyrics.markInstrumental", {}, "Mark as instrumental")}
          </Button>
        {:else}
          <p class="text-sm font-semibold text-brand-text-secondary">
            {i18n.t("playerBar.notPlaying")}
          </p>
          <p class="text-xs text-brand-text-secondary mt-1">{i18n.t("lyrics.lyricsHelpText")}</p>
        {/if}
      </div>
    {/if}
  </div>
</div>

{#if shareEntity}
  <ShareModal entity={shareEntity} onClose={() => (shareEntity = null)} />
{/if}
