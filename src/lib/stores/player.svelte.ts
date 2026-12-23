import { invoke } from "@tauri-apps/api/core";
import {
  type PlaybackState,
  type Playlist,
  type PlaylistItem,
  type Song,
  type ShuffleMode,
  type RepeatMode,
  type PlayState,
  type LoudnessGainSource,
  type PlayContext,
  type AudioPipelineInfo,
  type RadioSeed,
  type RadioResult,
  type OutputFallbackPayload,
  type OutputFallbackReason,
  type AudioBackendKind,
  type VolumeSafety,
  type StationNowPlaying,
} from "../types";
import { applySongStats, type SongStatsPayload } from "../utils/stats";
import { createEventScope } from "../utils/eventScope";
import { themeStore } from "./theme.svelte";
import { toastStore } from "./toast.svelte";
import { playlistsStore } from "./playlists.svelte";
import { i18n } from "./i18n.svelte";
import { showError, userErrorMessage } from "../utils/actionError";
import { prefs } from "./prefs.svelte";
import { isRemotePath, shortenQuotedUrls } from "../utils/remoteSource";
import { shuffleArray } from "../utils/shuffle";
import { AUDIO_BACKEND_LABEL_KEYS } from "../audioOutput";
import { PLAYER_DOCK_CLEARANCE_PX } from "../constants";

const playbackToasts = toastStore.channel("playback");

export interface CompletedSession {
  contextName: string;
  isQueue: boolean;
  songIds: number[];
  trackCount: number;
  completedAt?: number;
}

/** Toast text for each reason an output fell back to shared audio. */
const OUTPUT_FALLBACK_KEYS: Record<OutputFallbackReason, string> = {
  device_in_use: "outputFallbackDeviceInUse",
  exclusive_mode_disabled: "outputFallbackExclusiveDisabled",
  format_unsupported: "outputFallbackFormatUnsupported",
  unavailable: "outputFallbackUnavailable",
};

export class PlayerStore {
  state = $state<PlayState>("stopped");
  currentSong = $state<Song | null | undefined>(undefined);
  playlistId = $state<number | null | undefined>(undefined);
  playlistItemUuid = $state<string | null | undefined>(undefined);
  positionNanosec = $state<number>(0);
  volume = $state<number>(1.0);
  /** The volume safety ceiling (#1890); null until the first playback state. */
  volumeSafety = $state<VolumeSafety | null>(null);
  /** Playback speed (#2142); 1 is normal. Pitch is preserved. */
  playbackSpeed = $state<number>(1);
  shuffleMode = $state<ShuffleMode>("off");
  repeatMode = $state<RepeatMode>("off");
  stopAfterCurrent = $state<boolean>(false);
  loudnessSource = $state<LoudnessGainSource>("disabled");
  loudnessGainDb = $state<number | undefined>(undefined);
  audioPipeline = $state<AudioPipelineInfo | null>(null);
  /** Tracks remaining after the current one; populated from PlaybackState.
   * Only read for the queue-completion celebration (#182). */
  remainingPlaylistItems = $state<number>(0);
  /** Auto Continue (#1235): the backend tops up the Queue with similar songs
   * as it nears its end, so the Queue never "finishes". */
  autoContinue = $state<boolean>(false);
  /** 1-based index of the currently playing track within the active play order (#1605). */
  playlistIndex = $state<number | null>(null);
  /** Total number of tracks in the active play order (#1605). */
  playlistTotal = $state<number>(0);

  /**
   * Formatted progress string for the active playlist/queue (e.g. "3/10"),
   * or null if inactive, stopped, or playing a standalone single track (#1605).
   */
  get queueProgressText(): string | null {
    if (this.playlistIndex === null || this.playlistTotal <= 1) {
      return null;
    }
    return i18n.t(
      "miniplayer.queueProgress",
      { current: this.playlistIndex, total: this.playlistTotal },
      `${this.playlistIndex}/${this.playlistTotal}`,
    );
  }

  /** Session wrap state for finished queue/playlist (#1379). */
  completedSession = $state<CompletedSession | null>(null);
  private _lastSessionSongIds: number[] = [];
  private _playedSongIdsHistory: number[] = [];
  /** The name of the active playlist, album, or source context being played. */
  activeContextName = $state<string | undefined>(undefined);
  /** The track the playing station announces (#2008), from the
   *  `station-now-playing` event and every playback snapshot. Display-only:
   *  never on the song row, never scrobbled. */
  stationNowPlaying = $state<StationNowPlaying | null>(null);
  /** Whether the current track supports seeking (backend capability, #2320). */
  canSeek = $state<boolean>(false);
  /** Title to display for the current song: the track a station announces,
   *  else "Nothing playing" when there is no song, "Unknown Song" when the
   *  song has no title tag (#1246). */
  get currentSongDisplayTitle(): string {
    if (!this.currentSong) return i18n.t("playerBar.notPlaying");
    if (this.stationNowPlaying) return this.stationNowPlaying.title;
    return this.currentSong.title || i18n.t("collection.unknownSong");
  }
  /** The line under the title: the announced artist and the station's name
   *  while a station announces a track, else the song's artist. Empty when
   *  nothing is loaded. */
  get currentSongDisplaySubtitle(): string {
    const song = this.currentSong;
    if (!song) return "";
    const np = this.stationNowPlaying;
    if (np) {
      const station = song.title || i18n.t("collection.unknownSong");
      return np.artist ? `${np.artist} · ${station}` : station;
    }
    return song.artist || i18n.t("collection.unknownArtist");
  }
  /** Height at the bottom of the viewport covered by the floating PlayerBar dock;
   *  0 when no song is loaded and the dock is hidden. Floating menus and modals
   *  keep clear of it. */
  get dockClearancePx(): number {
    return this.currentSong ? PLAYER_DOCK_CLEARANCE_PX : 0;
  }
  /** Previous playback state for detecting playing→stopped transitions. */
  private _previousState: PlayState = "stopped";

  /** Titles pending a "couldn't play" toast — batched so a run of consecutive
   *  unavailable tracks (e.g. a whole disconnected drive) shows one summary
   *  toast instead of a notification per failed track. */
  private _playbackErrorBatch: {
    title: string;
    path: string | null;
    isLive: boolean;
    message: string;
    offline: boolean;
  }[] = [];
  private _playbackErrorTimer: ReturnType<typeof setTimeout> | null = null;
  private _outputUnavailableToastId: number | null = null;
  private _startFailedToastId: number | null = null;
  private _outputFallbackToastId: number | null = null;
  /** The backend the shown fallback toast is about. */
  private _outputFallbackRequested: AudioBackendKind | null = null;
  private events = createEventScope(import.meta.hot);

  constructor() {
    this.init();
  }

  private async init() {
    try {
      const initialState: PlaybackState = await invoke("get_playback_state");
      this.updateState(initialState);
      themeStore.updateArtworkColors(this.currentSong ?? undefined);

      // Listen for position changes (emitted every ~250ms or on seek)
      await this.events.listen<{ position_nanosec: number }>("playback-position", (event) => {
        this.positionNanosec = event.payload.position_nanosec;
      });

      await this.events.listen<PlaybackState>("playback-state", async (event) => {
        const oldSongId = this.currentSong?.id;
        const oldItemUuid = this.playlistItemUuid;
        const oldSongAlbum = this.currentSong?.album;
        const wasPlaying = this._previousState === "playing";
        const prevShuffle = this.shuffleMode;
        const oldPlaylistId = this.playlistId;
        const oldContextName = this.activeContextName;
        this.updateState(event.payload);
        this._previousState = this.state;
        if (prevShuffle !== this.shuffleMode && playlistsStore.activePlaylistId !== null) {
          await playlistsStore.selectPlaylist(playlistsStore.activePlaylistId);
        }
        if (this.currentSong?.id !== oldSongId || this.playlistItemUuid !== oldItemUuid) {
          themeStore.updateArtworkColors(this.currentSong ?? undefined);
        }
        if (this.currentSong?.id) {
          this.completedSession = null;
          if (!this._playedSongIdsHistory.includes(this.currentSong.id)) {
            this._playedSongIdsHistory.push(this.currentSong.id);
          }
        }

        // End of playback: stopped naturally after the last track with
        // nothing left. Records the session for the miniplayer and Immersive
        // wrap cards and clears a finished Queue. Running out of music is not
        // a celebration, so nothing toasts here (#2599).
        if (
          wasPlaying &&
          this.state === "stopped" &&
          this.remainingPlaylistItems === 0 &&
          !this.currentSong
        ) {
          // The backend plays everything through a playlist id (ad-hoc play
          // goes into the Queue), so the Queue is identified by id, never by
          // the context's display name.
          let queue: Playlist | undefined;
          try {
            queue = await playlistsStore.requireQueue();
          } catch (err) {
            console.error("Failed to resolve Queue at end of playback:", err);
          }
          const isQueue = queue !== undefined && oldPlaylistId === queue.id;

          const sessionTracks =
            this._lastSessionSongIds.length > 0
              ? [...this._lastSessionSongIds]
              : [...this._playedSongIdsHistory];

          const contextName = oldContextName || (isQueue ? i18n.t("playerBar.queueTitle") : "");
          this.completedSession = {
            contextName,
            isQueue,
            songIds: sessionTracks,
            trackCount: sessionTracks.length,
            completedAt: Date.now(),
          };

          if (queue && isQueue) {
            await playlistsStore.clearPlaylist(queue.id);
          }
        }
      });

      await this.events.listen<{ song: Song | null; pipeline?: AudioPipelineInfo | null }>(
        "track-changed",
        async (event) => {
          this.currentSong = event.payload.song || undefined;
          this.audioPipeline = event.payload.pipeline ?? null;
          themeStore.updateArtworkColors(this.currentSong);
          if (this.currentSong?.id) {
            this.completedSession = null;
            if (!this._playedSongIdsHistory.includes(this.currentSong.id)) {
              this._playedSongIdsHistory.push(this.currentSong.id);
            }
          }
        },
      );

      await this.events.listen<StationNowPlaying | null>("station-now-playing", (event) => {
        this.stationNowPlaying = event.payload ?? null;
      });

      await this.events.listen<AudioPipelineInfo | null>("audio-pipeline-changed", (event) => {
        this.audioPipeline = event.payload;
        this.noteOutputRestored(event.payload);
      });

      // A song couldn't be opened/decoded (e.g. its file just vanished —
      // watched drive disconnected). The backend already skips past it; this
      // just tells the user why playback jumped. Batched (see
      // _playbackErrorBatch) because a disconnected drive mid-playlist can
      // fail several consecutive tracks in a row before the backend's
      // circuit breaker stops it — one toast per failure would be a
      // notification avalanche.
      await this.events.listen<{
        songId: number;
        title: string | null;
        path: string | null;
        isLive?: boolean;
        message: string;
        offline?: boolean;
      }>("playback-error", (event) => {
        this._playbackErrorBatch.push({
          title: event.payload.title || i18n.t("collection.unknownSong"),
          path: event.payload.path,
          isLive: event.payload.isLive === true,
          message: event.payload.message,
          offline: event.payload.offline === true,
        });
        if (this._playbackErrorTimer) clearTimeout(this._playbackErrorTimer);
        this._playbackErrorTimer = setTimeout(() => this.flushPlaybackErrorToast(), 400);
      });

      // The output device couldn't be opened. The backend already parked the
      // track paused at its position; this just says why. Persistent (no
      // durationMs), and each failed retry replaces the previous toast
      // instead of stacking another one.
      await this.events.listen("audio-output-unavailable", () => {
        if (this._outputUnavailableToastId !== null)
          toastStore.dismiss(this._outputUnavailableToastId);
        this._outputUnavailableToastId = playbackToasts.show(
          i18n.t(
            "playerBar.outputUnavailableToast",
            undefined,
            "Audio output unavailable. Connect a device and press play.",
          ),
          "error",
        );
      });

      // The chosen bit-perfect output couldn't open and playback went on through
      // shared audio. Persistent, replaced on each fallback, with a retry for
      // when the cause (another app holding the device) has gone away.
      await this.events.listen<OutputFallbackPayload>("audio-output-fallback", (event) => {
        const { requested, reason } = event.payload;
        const mode = i18n.t(AUDIO_BACKEND_LABEL_KEYS[requested]);
        if (this._outputFallbackToastId !== null) toastStore.dismiss(this._outputFallbackToastId);
        this._outputFallbackRequested = requested;
        this._outputFallbackToastId = playbackToasts.show(
          i18n.t(`playerBar.${OUTPUT_FALLBACK_KEYS[reason]}`, { mode }),
          "warning",
          undefined,
          undefined,
          {
            label: i18n.t("playerBar.tryAgain"),
            onClick: () => void prefs.reapplyAudioOutput().catch(() => {}),
            icon: "refresh",
          },
        );
      });

      // Keep the current song's stats in sync when they change elsewhere
      // (rating edits in list views, scrobble-point playcount bumps).
      await this.events.listen<SongStatsPayload>("song-stats-changed", (event) => {
        if (this.currentSong && this.currentSong.id === event.payload.song_id) {
          applySongStats(this.currentSong, event.payload);
        }
      });

      const initialPipeline = await invoke<AudioPipelineInfo | null>(
        "get_audio_pipeline_info",
      ).catch(() => null);
      if (initialPipeline) {
        this.audioPipeline = initialPipeline;
      }
    } catch (err) {
      console.error("Failed to initialize PlayerStore:", err);
    }
  }

  /** The output a fallback toast is about opened after all (Try Again, or the
   * device came back): replace the toast. Moving off shared output always
   * pauses (the device's volume can differ from the system volume), so say so. */
  private noteOutputRestored(pipeline: AudioPipelineInfo | null) {
    if (this._outputFallbackToastId === null || this._outputFallbackRequested === null) return;
    if (!pipeline || pipeline.output_fell_back || !pipeline.output_bypasses_mixer) return;
    const mode = i18n.t(AUDIO_BACKEND_LABEL_KEYS[this._outputFallbackRequested]);
    toastStore.dismiss(this._outputFallbackToastId);
    this._outputFallbackToastId = null;
    this._outputFallbackRequested = null;
    playbackToasts.show(i18n.t("playerBar.outputRestored", { mode }), "success");
  }

  private flushPlaybackErrorToast() {
    const failures = this._playbackErrorBatch;
    this._playbackErrorBatch = [];
    this._playbackErrorTimer = null;
    if (failures.length === 0) return;

    // Skipping past refused songs reads as one thing: the app is Offline.
    if (failures.every((f) => f.offline)) {
      toastStore.show(i18n.t("playerBar.offlineRefusedToast"), "error");
      return;
    }

    if (failures.length === 1) {
      const { title, path, isLive, message } = failures[0];
      // A remote song (WebDAV/OpenSubsonic, #916) fails for reasons other than
      // a missing file — bad credentials, server down — so surface the
      // backend's reason instead of "file not found".
      // A coded failure (OneDrive) is translated; the template adds its own stop.
      const reason =
        message &&
        shortenQuotedUrls((userErrorMessage(message) ?? message).trim().replace(/[.。।\s]+$/, ""));
      const isSpecificLiveReason =
        isLive &&
        reason &&
        (reason.startsWith("Can't play ") ||
          /encrypted|isn't supported|not an audio stream|codec|has no supported|no audio in/i.test(
            reason,
          ));
      if (isLive && !isSpecificLiveReason) {
        toastStore.show(
          i18n.t("playerBar.stationOfflineToast", { title }, `"${title}" — Station offline.`),
          "error",
        );
      } else if (isSpecificLiveReason) {
        toastStore.show(`"${title}" — ${reason}.`, "error");
      } else if (isRemotePath(path) && reason) {
        toastStore.show(
          i18n.t(
            "playerBar.trackSkippedRemoteToast",
            { title, message: reason },
            `Couldn't play "${title}" — ${reason}. Skipped.`,
          ),
          "error",
        );
      } else {
        toastStore.show(
          i18n.t(
            "playerBar.trackSkippedToast",
            { title },
            `Couldn't play "${title}" — file not found. Skipped.`,
          ),
          "error",
        );
      }
    } else {
      toastStore.show(i18n.plural("playerBar.tracksSkippedToast", failures.length), "error");
    }
  }

  private updateState(state: PlaybackState) {
    if (!state) return;
    this.state = state.state;
    this.currentSong = state.current_song;
    this.playlistId = state.playlist_id;
    this.playlistItemUuid = state.playlist_item_uuid;
    this.positionNanosec = state.position_nanosec;
    this.canSeek = state.can_seek ?? false;
    this.volume = state.volume;
    this.volumeSafety = state.volume_safety ?? null;
    this.playbackSpeed = state.playback_speed ?? 1;
    this.shuffleMode = state.shuffle_mode;
    this.repeatMode = state.repeat_mode;
    this.stopAfterCurrent = state.stop_after_current;
    this.loudnessSource = state.loudness_source;
    this.loudnessGainDb = state.loudness_gain_db ?? undefined;
    this.remainingPlaylistItems = state.remaining_playlist_items ?? 0;
    this.autoContinue = state.auto_continue ?? false;
    this.playlistIndex = state.playlist_index ?? null;
    this.playlistTotal = state.playlist_total ?? 0;
    this.stationNowPlaying = state.station_now_playing ?? null;
    if (!state.current_song) {
      this.audioPipeline = null;
    } else if (this.audioPipeline) {
      this.audioPipeline.loudness_source = state.loudness_source;
      this.audioPipeline.loudness_gain_db = state.loudness_gain_db ?? undefined;
    }
  }

  /** Force a refresh of the playback state from the backend (e.g., after tags are edited) */
  async refreshPlaybackState() {
    try {
      const state = await invoke<PlaybackState>("get_playback_state");
      this.updateState(state);
      if (this.currentSong) {
        themeStore.updateArtworkColors(this.currentSong);
      }
    } catch (err) {
      console.error("[PlayerStore] Failed to refresh playback state:", err);
    }
  }

  // Playback Control Actions
  async playSong(songId: number) {
    this._lastSessionSongIds = [songId];
    this._playedSongIdsHistory = [songId];
    this.completedSession = null;
    const started = await this.tryStart(
      () => invoke("play_song", { songId }),
      () => this.playSong(songId),
    );
    if (!started) return;
    await playlistsStore.refreshPlaylists();
    // The song is already playing, so a Queue that can't be read back only
    // leaves the view where it was.
    const queuePl = playlistsStore.queuePlaylist;
    if (!queuePl) return;
    this.activeContextName = i18n.t("playerBar.queueTitle");
    await playlistsStore.selectPlaylist(queuePl.id);
  }

  /**
   * Runs `start`, a command that begins playback. A refusal is reported here,
   * with a Try again that calls `retry`, and resolves false rather than
   * throwing, so callers of the play methods have nothing to catch.
   */
  private async tryStart(
    start: () => Promise<unknown>,
    retry: () => Promise<unknown>,
  ): Promise<boolean> {
    try {
      await start();
      this.dismissStartFailure();
      return true;
    } catch (error) {
      this.dismissStartFailure();
      this._startFailedToastId = showError(i18n.t("playerBar.playbackStartFailedToast"), error, {
        label: i18n.t("playerBar.tryAgain"),
        onClick: () => void retry(),
        icon: "refresh",
      });
      return false;
    }
  }

  /** One failure notification at a time, gone once something does start. */
  private dismissStartFailure() {
    if (this._startFailedToastId === null) return;
    toastStore.dismiss(this._startFailedToastId);
    this._startFailedToastId = null;
  }

  private async syncQueuePlaylist(queuePl: { id: number } | null | undefined) {
    if (!queuePl) return;
    // Only reload activePlaylistTracks when the Queue is currently open;
    // otherwise we'd clobber the user's open custom playlist view.
    if (playlistsStore.activePlaylistId === queuePl.id) {
      await playlistsStore.selectPlaylist(queuePl.id);
    }
    await playlistsStore.refreshPlaylists();
  }

  async playSongs(
    songIds: number[],
    startIndex: number,
    playlistId?: number,
    context?: PlayContext,
    contextName?: string,
  ) {
    this._lastSessionSongIds = [...songIds];
    this._playedSongIdsHistory = [];
    this.completedSession = null;
    let queuePl: Playlist | undefined;
    // A missing Queue is reported like a refused `play_songs`.
    const start = async () => {
      queuePl = await playlistsStore.requireQueue();
      const effectivePlaylistId = playlistId ?? queuePl.id;
      if (contextName) {
        this.activeContextName = contextName;
      } else if (context?.type === "album" && context.album) {
        this.activeContextName = context.album;
      } else if (context?.type === "playlist" && context.playlistId) {
        const pl = playlistsStore.playlists.find((p) => p.id === context.playlistId);
        if (pl) this.activeContextName = pl.name;
      } else if (effectivePlaylistId) {
        const pl = playlistsStore.playlists.find((p) => p.id === effectivePlaylistId);
        if (pl) this.activeContextName = pl.name;
      } else {
        this.activeContextName = undefined;
      }

      await invoke("play_songs", {
        songIds,
        startIndex,
        playlistId: playlistId ?? null,
        context: context ?? null,
      });
    };
    const retry = () => this.playSongs(songIds, startIndex, playlistId, context, contextName);
    if (!(await this.tryStart(start, retry))) return;

    await this.syncQueuePlaylist(queuePl);
  }

  /** Replay the tracks from the just-finished queue/playlist session (#1379) */
  async replayCompletedSession() {
    if (!this.completedSession || this.completedSession.songIds.length === 0) return;
    const { songIds, contextName } = this.completedSession;
    const queuePl = await playlistsStore.requireQueue();
    await this.playSongs(
      songIds,
      0,
      queuePl?.id,
      undefined,
      contextName || i18n.t("playerBar.queueTitle"),
    );
  }

  /** 1-click continuation: shuffle library tracks into the queue and begin playback (#1379) */
  async shuffleLibrary(librarySongs: Song[]) {
    if (!librarySongs || librarySongs.length === 0) return;
    const queuePl = await playlistsStore.requireQueue();
    const shuffledIds = shuffleArray(librarySongs.map((s) => s.id));
    await this.setShuffleMode("off");
    await this.playSongs(shuffledIds, 0, queuePl?.id, undefined, i18n.t("playerBar.queueTitle"));
  }

  /** Generate and start playback of a local library radio queue (#1579). */
  async startRadio(seed: RadioSeed, limit?: number): Promise<RadioResult> {
    const result = await invoke<RadioResult>("start_radio", { seed, limit: limit ?? null });
    if (!result) return { songIds: [], contextName: "", seedTitle: "", songCount: 0 };
    this._lastSessionSongIds = [...(result.songIds || [])];
    this._playedSongIdsHistory = [];
    this.completedSession = null;
    this.activeContextName = result.contextName;

    const queuePl = playlistsStore.queuePlaylist;
    await this.syncQueuePlaylist(queuePl);
    toastStore.show(
      i18n.t(
        "playlists.startRadioToast",
        { name: result.seedTitle, count: result.songCount },
        `Started ${result.seedTitle} Radio (${result.songCount} songs)`,
      ),
    );
    return result;
  }

  async playPlaylistItem(playlistId: number, itemIndex: number, context?: PlayContext) {
    const pl = playlistsStore.playlists.find((p) => p.id === playlistId);
    if (pl) this.activeContextName = pl.name;
    await this.tryStart(
      () => invoke("play_playlist_item", { playlistId, itemIndex, context: context ?? null }),
      () => this.playPlaylistItem(playlistId, itemIndex, context),
    );
  }

  async playPlaylistItemByUuid(playlistId: number, uuid: string) {
    const pl = playlistsStore.playlists.find((p) => p.id === playlistId);
    if (pl) this.activeContextName = pl.name;
    await this.tryStart(
      () => invoke("play_playlist_item_by_uuid", { playlistId, uuid }),
      () => this.playPlaylistItemByUuid(playlistId, uuid),
    );
  }

  async pause() {
    await invoke("pause");
  }

  async resume() {
    await this.tryStart(
      () => invoke("resume"),
      () => this.resume(),
    );
  }

  async togglePlayPause() {
    if (this.state === "playing") {
      await this.pause();
    } else if (!this.currentSong && this.completedSession) {
      await this.replayCompletedSession();
    } else {
      await this.resume();
    }
  }

  async stop() {
    await invoke("stop");
  }

  async next() {
    await invoke("next_track");
  }

  async previous() {
    await invoke("previous_track");
  }

  async seek(positionNs: number) {
    if (!this.canSeek) return;
    const roundedNs = Math.round(positionNs);
    this.positionNanosec = roundedNs;
    console.log(
      "[PlayerStore] Seeking to nanoseconds (rounded):",
      roundedNs,
      "original float:",
      positionNs,
    );
    await invoke("seek_to", { positionNanosec: roundedNs });
  }

  async seekRelative(deltaNs: number) {
    if (!this.canSeek) return;
    const durationNs = this.currentSong?.length_nanosec;
    const maxPositionNs = typeof durationNs === "number" ? durationNs : Number.POSITIVE_INFINITY;
    const nextPositionNs = Math.min(Math.max(this.positionNanosec + deltaNs, 0), maxPositionNs);
    await this.seek(nextPositionNs);
  }

  /** The backend may cap `vol` at the safety ceiling (#1890), so keep the
   * level it reports applying rather than the one asked for. */
  async setVolume(vol: number) {
    this.volume = await invoke<number>("set_volume", { volume: vol });
  }

  /** The backend clamps to 0.25-3.0 in 0.05 steps, so keep the speed it reports applying
   * rather than the one asked for. */
  async setPlaybackSpeed(speed: number) {
    this.playbackSpeed = await invoke<number>("set_playback_speed", { speed });
  }

  /** Turn the volume safety ceiling on or off and set its level; the result
   * (and any volume it lowered) arrives as `playback-state`. */
  async setVolumeSafety(enabled: boolean, ceiling: number) {
    await invoke("set_volume_safety", { enabled, ceiling });
  }

  async adjustVolume(delta: number) {
    const nextVolume = Math.round(Math.min(Math.max(this.volume + delta, 0), 1) * 100) / 100;
    await this.setVolume(nextVolume);
  }

  async setShuffleMode(mode: ShuffleMode) {
    this.shuffleMode = mode;
    await invoke("set_shuffle_mode", { mode });
    if (playlistsStore.activePlaylistId !== null) {
      await playlistsStore.selectPlaylist(playlistsStore.activePlaylistId);
    }
  }

  async setRepeatMode(mode: RepeatMode) {
    this.repeatMode = mode;
    await invoke("set_repeat_mode", { mode });
  }

  /** The backend persists the flag and echoes it back via `playback-state`. */
  async setAutoContinue(enabled: boolean) {
    await invoke("set_auto_continue", { enabled });
  }

  /** Rate the current track (-1 clears; 0.5–5.0 sets rating). */
  async rateCurrent(rating: number) {
    if (!this.currentSong) return;
    this.currentSong.rating = await invoke<number>("set_song_rating", {
      songId: this.currentSong.id,
      rating,
    });
  }

  /** Set loved state for the current track (1 = loved, 0 = neutral, -1 = hated). */
  async setLovedCurrent(loved: number) {
    if (!this.currentSong) return;
    this.currentSong.loved = await invoke<number>("set_song_loved", {
      songId: this.currentSong.id,
      loved,
    });
  }

  /** Toggle loved state for the current track (0 -> 1 -> 0, or -1 -> 0). */
  async toggleLovedCurrent() {
    if (!this.currentSong) return;
    const current = this.currentSong.loved ?? 0;
    const next = current === 1 ? 0 : current === -1 ? 0 : 1;
    await this.setLovedCurrent(next);
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
  }
}

export const playerStore = new PlayerStore();
