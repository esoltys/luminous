// Luminous Music Player — Backend Entry Point
//
// Module structure:
//   db        — SQLite schema, connection pool, migrations
//   models    — Core data types (Song, PlaylistItem, etc.)
//   commands  — All #[tauri::command] handlers
//   audio     — Symphonia + CPAL audio pipeline
//   player    — Playback state machine (shuffle, repeat, queue)
//   collection — Library scanner + file watcher
//   playlist  — Playlist CRUD + undo/redo

pub mod album_key;
pub mod artist_folder;
pub mod artist_image;
pub mod audio;
pub mod automix;
pub mod background_reads;
pub mod band_waveform;
pub mod biomanager;
pub mod bridge;
pub mod clock;
pub mod collection;
pub mod commands;
pub mod context;
pub mod continue_mix;
pub mod covermanager;
pub mod curation;
pub mod custom_cover;
pub mod db;
pub mod default_apps;
pub mod devices;
pub mod diagnostics;
pub mod discord;
pub mod discover;
pub mod document_portal;
pub mod eq_store;
pub mod fade;
pub mod ffmpeg;
pub mod file_failure;
pub mod files;
pub mod filter_parser;
pub mod fresh_releases;
pub mod genre_aliases;
pub mod hierarchy_sidecar;
pub mod hls;
pub mod install_format;
pub mod language;
pub mod library_paths;
pub mod loudness;
pub mod lyrics;
pub mod media_session;
pub mod media_source;
pub mod metadata_blocklist;
pub mod mixes;
pub mod models;
pub mod musical;
pub mod native_labels;
pub mod network_policy;
pub mod now_playing;
pub mod onedrive;
pub mod organizer;
pub mod paths;
pub mod picard;
pub mod pins;
mod playback_events;
pub mod player;
pub mod playlist;
pub mod problem_report;
pub mod profiles;
pub mod provenance;
pub mod quick_start;
pub mod radio;
pub mod radio_directory;
pub mod radio_listening;
pub mod ratings_sync;
mod remote_folder_art;
pub mod remote_probe;
pub mod remote_scheduler;
pub mod restart_manager;
pub mod scrobbler;
pub mod secrets;
pub mod settings_files;
pub mod shader_presets;
pub mod shell_open;
pub mod similar_artists;
pub mod song_mix;
pub mod stall_monitor;
pub mod stats;
pub mod stats_summary;
pub mod subsonic;
pub mod sync;
pub mod sync_key;
pub mod system_info;
pub mod tag_cleanup;
pub mod tag_history;
pub mod tags;
#[cfg(target_os = "windows")]
pub mod taskbar;
pub mod test_guard;
pub mod track_edges;
pub mod tray;
pub mod ui_preferences;
pub mod user_error;
pub mod waveform;
pub mod webdav;
pub mod webview_recovery;
mod weekly_chart;
pub mod weighted_shuffle;

use std::sync::Arc;
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, ShortcutState};
use tokio::sync::Mutex;

pub use audio::AudioEngine;
pub use covermanager::CoverManager;
pub use db::Database;
pub use player::Player;
pub use playlist::PlaylistManager;

/// How the app identifies itself to the servers it talks to. Some refuse
/// requests without a `User-Agent` (#2982, #3105), and `reqwest` sends none by
/// default: give this to every HTTP client. The clients in `luminous_remote`
/// require one.
pub const APP_USER_AGENT: &str = concat!("LuminousMusicPlayer/", env!("CARGO_PKG_VERSION"));

/// Shared application state injected into every Tauri command.
pub struct AppState {
    pub db: Arc<Database>,
    /// The player's position writer, kept beside it so quitting can flush it
    /// without waiting for the player lock.
    pub position_saver: player::PositionSaver,
    pub audio: Arc<Mutex<AudioEngine>>,
    /// Kept beside the engine so switching a feed never waits for its lock.
    pub visualizer_feeds: luminous_audio::VisualizerFeeds,
    pub player: Arc<Mutex<Player>>,
    pub volume_before_mute: Arc<Mutex<f32>>,
    pub playlists: Arc<Mutex<PlaylistManager>>,
    pub cover_manager: Arc<CoverManager>,
    pub watcher: Arc<collection::FolderWatch>,
    /// Pause depth, not a bool — see `collection::WatcherPauseGuard`. A count
    /// (rather than a flag) lets overlapping self-inflicted writes (e.g. a
    /// scan and a tag-editor save close together) each hold their own pause
    /// without one's release re-arming the watcher while the other is still
    /// writing.
    pub watcher_paused: Arc<std::sync::atomic::AtomicU32>,
    /// Path-aware companion to `watcher_paused` — see `collection::SelfWriteTracker` (#514).
    pub self_writes: Arc<collection::SelfWriteTracker>,
    pub startup_file: Mutex<Option<String>>,
    /// OS "Now Playing" integration handle (#80) — `None` when the platform
    /// integration failed to initialize (unsupported desktop, no session
    /// bus, etc), in which case Luminous simply runs without it.
    pub media_session: Option<media_session::MediaSessionHandle>,
    /// Whether closing the main window hides it to the tray instead of
    /// quitting (off by default — see `tray.rs`). An atomic rather than a DB
    /// read on every close event, since `tray.rs`'s `CloseRequested` handler
    /// needs this synchronously; kept in sync with the `app_state` row of
    /// the same name by `commands::settings::set_minimize_to_tray_enabled`.
    pub minimize_to_tray: Arc<std::sync::atomic::AtomicBool>,
    pub scrobbler: Arc<scrobbler::ScrobblerManager>,
    pub onedrive: Arc<onedrive::OneDriveManager>,
    pub onedrive_backup: Arc<onedrive::backup::BackupCoordinator>,
    pub onedrive_sync: Arc<onedrive::sync::SyncCoordinator>,
    /// Per-server periodic auto-sync timers for remote servers (WebDAV #1082, OpenSubsonic #1162).
    pub remote_auto_sync: Arc<remote_scheduler::AutoSyncScheduler>,
    /// Portable Genres/Artist Tags hierarchy in the default library (#1312).
    pub hierarchy_sidecar: Arc<hierarchy_sidecar::HierarchySidecar>,
    /// Store entitlement and delivery for add-on themes (#1414).
    pub addons: Arc<luminous_addons::AddonManager>,
    /// Whether audio is actively streaming from a remote source (WebDAV or Subsonic).
    /// Used by background workers (sync, remote cover fetches) to yield or throttle
    /// concurrency and prevent server worker / bandwidth starvation (#1785).
    pub remote_streaming_active: Arc<std::sync::atomic::AtomicBool>,
    /// In-memory registry for pending mass-removal incidents (#1582).
    pub mass_removal_registry: Arc<parking_lot::Mutex<collection::MassRemovalRegistry>>,
    /// Connected portable players and removable drives (#835).
    pub devices: Arc<devices::DeviceMonitor>,
    /// Converts files for devices and keeps the transcode cache (#838).
    pub transcoder: Arc<luminous_transcode::Transcoder>,
    /// Plans and runs syncs to devices (#836).
    pub device_sync: Arc<devices::sync::DeviceSync>,
    /// Playback device name whose EQ state is currently loaded in `audio`.
    pub active_eq_device: Arc<parking_lot::Mutex<String>>,
    /// Session cache for ListenBrainz similar-artist lookups (#2289).
    pub similar_artists: Arc<similar_artists::SimilarArtistsCache>,
    /// In-memory 30-minute cache for computed mixes (#2295, #2296).
    pub mixes: Arc<mixes::MixCache>,
}

/// Suppresses stock webview browser chrome — reload/find/print keybindings and
/// the native right-click menu — so Luminous reads as a native app rather than
/// a webview (#212). The only carve-out is `DEV_TOOLS` in debug builds, so
/// `Ctrl+Shift+I` still opens devtools under `cargo tauri dev`; everything
/// else (including the context menu and reload) is suppressed in both debug
/// and release builds.
///
/// Zoom (`Ctrl+Plus/Minus`, `Ctrl+MouseWheel`, pinch-to-zoom) isn't covered by
/// the plugin's cross-platform JS flags, so on Windows it's additionally
/// killed at the WebView2 settings level via the `platform-windows` feature.
/// `browser_accelerator_keys` is WebView2's blanket switch for the same
/// shortcuts `Flags` targets (plus zoom, plus devtools) — only flipped off in
/// release so it doesn't fight the devtools carve-out above.
fn build_prevent_default_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_prevent_default::Flags;

    let flags = if cfg!(debug_assertions) {
        Flags::all().difference(Flags::DEV_TOOLS)
    } else {
        Flags::all()
    };
    let builder = tauri_plugin_prevent_default::Builder::new().with_flags(flags);

    #[cfg(target_os = "windows")]
    let builder = {
        use tauri_plugin_prevent_default::PlatformOptions;
        let mut platform = PlatformOptions::new().pinch_zoom(false).zoom_control(false);
        if !cfg!(debug_assertions) {
            platform = platform.browser_accelerator_keys(false);
        }
        builder.platform(platform)
    };

    builder.build()
}

/// Env vars that turn off WebKitGTK's GPU rendering. Luminous never sets
/// them itself: the AppImage used to (#370, #383), against a blank-window
/// bug on Mesa 25+/Wayland that tauri-bundler 2.10 fixed at the source
/// (#1301). A user can still set them by hand on a broken GPU stack, and the
/// frontend then swaps in its no-compositing fallbacks.
#[cfg(target_os = "linux")]
const LINUX_WEBKITGTK_RENDERING_ENV_VARS: &[&str] = &[
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    "WEBKIT_DISABLE_DMABUF_RENDERER",
];

/// Whether any of `LINUX_WEBKITGTK_RENDERING_ENV_VARS` is set for this
/// process (WebKitGTK treats any value other than "0" as set). Takes the env
/// lookup as a parameter so it's testable without mutating the process env.
#[cfg(target_os = "linux")]
fn webkitgtk_gpu_rendering_disabled_by(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    LINUX_WEBKITGTK_RENDERING_ENV_VARS
        .iter()
        .any(|key| get(key).is_some_and(|value| value != "0"))
}

/// See `webkitgtk_gpu_rendering_disabled_by()`. Always false off Linux.
pub(crate) fn webkitgtk_gpu_rendering_disabled() -> bool {
    #[cfg(target_os = "linux")]
    {
        webkitgtk_gpu_rendering_disabled_by(|key| std::env::var_os(key))
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Appends WebView2's occlusion-calculation-disabling flag to an existing
/// `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` value, without duplicating it if
/// already present. Factored out of `run()`'s `cfg(target_os = "windows")`
/// block as a pure string function so it's unit-testable on any host.
///
/// Regression test for the Windows "blank app after being minimized/
/// occluded" failure: Chromium's CalculateNativeWinOcclusion feature
/// suspends WebView2's rendering pipeline when the window is minimized or
/// occluded, and it can fail to resume/repaint on restore. Without this
/// flag set before the webview is created, restoring the window shows a
/// blank surface.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn with_webview2_occlusion_disabled(current: &str) -> String {
    let feature = "CalculateNativeWinOcclusion";
    if current.contains(feature) {
        return current.to_string();
    }
    if current.is_empty() {
        return format!("--disable-features={}", feature);
    }
    const PREFIX: &str = "--disable-features=";
    if let Some(pos) = current.find(PREFIX) {
        let value_start = pos + PREFIX.len();
        let value_end = current[value_start..]
            .find(char::is_whitespace)
            .map(|offset| value_start + offset)
            .unwrap_or(current.len());

        let before = &current[..value_end];
        let after = &current[value_end..];
        if current[value_start..value_end].is_empty() {
            format!("{}{}{}", before, feature, after)
        } else {
            format!("{},{}{}", before, feature, after)
        }
    } else {
        format!("{} --disable-features={}", current, feature)
    }
}

/// Appends the Chromium switches that keep a minimized/hidden WebView2's
/// renderer process from being deprioritized, to an existing
/// `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` value, without duplicating any
/// that are already present.
///
/// Regression test for #884: Chromium's own renderer-backgrounding drops a
/// hidden/minimized page's renderer process to background OS scheduling
/// priority (Windows 11 shows this as "Efficiency Mode" in Task Manager) and
/// throttles its timers. Luminous's audio plays natively via CPAL, never
/// through the DOM, so Chromium has no signal that the page still matters
/// while minimized — and un-throttling after a long minimize isn't instant,
/// leaving the window blank for up to a minute after restore. This is a
/// distinct mechanism from `with_webview2_occlusion_disabled`'s
/// `CalculateNativeWinOcclusion` (a rendering-pipeline feature): backgrounding
/// is a process-priority/timer-throttling behavior that persists even with
/// occlusion calculation disabled.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn with_webview2_backgrounding_disabled(current: &str) -> String {
    const SWITCHES: &[&str] = &[
        "--disable-renderer-backgrounding",
        "--disable-backgrounding-occluded-windows",
        "--disable-background-timer-throttling",
    ];
    let mut result = current.to_string();
    for switch in SWITCHES {
        if !result.contains(switch) {
            if result.is_empty() {
                result = switch.to_string();
            } else {
                result.push(' ');
                result.push_str(switch);
            }
        }
    }
    result
}

/// Loopback port both platforms' remote-devtools channels listen on when
/// `LUMINOUS_REMOTE_DEVTOOLS` is set — see `remote_devtools_enabled()`. One
/// fixed port keeps the instructions identical across OSes (navigate to
/// `http://127.0.0.1:9222`) rather than needing per-platform documentation.
const REMOTE_DEVTOOLS_PORT: u16 = 9222;

/// Resolves the loopback port for the remote-devtools channel.
/// Defaults to `REMOTE_DEVTOOLS_PORT` (9222), but can be overridden via
/// `LUMINOUS_REMOTE_DEVTOOLS_PORT` (or `CDP_PORT`) to prevent port collisions
/// or allow external capture runners to assign dynamic ports.
pub(crate) fn remote_devtools_port() -> u16 {
    std::env::var("LUMINOUS_REMOTE_DEVTOOLS_PORT")
        .or_else(|_| std::env::var("CDP_PORT"))
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&p| p > 0)
        .unwrap_or(REMOTE_DEVTOOLS_PORT)
}

/// Whether the opt-in remote-devtools channel (see `REMOTE_DEVTOOLS_PORT`)
/// should be wired up for this run. Gated on either the non-release `capture`
/// feature flavor, or a debug build with an explicit env var (`LUMINOUS_REMOTE_DEVTOOLS=true`),
/// so it can never ship enabled in a release build or surprise a user who didn't ask for an
/// unauthenticated loopback inspector server.
pub(crate) fn remote_devtools_enabled() -> bool {
    cfg!(feature = "capture")
        || (cfg!(debug_assertions) && std::env::var_os("LUMINOUS_REMOTE_DEVTOOLS").is_some())
}

/// Whether this run hides the first-launch surfaces (welcome modal, walkthrough
/// tour, what's-new modal, sync setup walkthrough). Set by `LUMINOUS_SKIP_FIRST_RUN`
/// for scripted and agent checks that start from a fresh profile. It hides them
/// for this run only: nothing is recorded in the profile, so a normal launch of
/// the same profile still shows them. Honored in every build because it opens no
/// port and exposes no data, and the builds agents check are release builds.
pub(crate) fn first_run_skipped() -> bool {
    first_run_skipped_from(std::env::var("LUMINOUS_SKIP_FIRST_RUN").ok().as_deref())
}

/// Empty, `0` and `false` (any case) are off; anything else is on.
fn first_run_skipped_from(value: Option<&str>) -> bool {
    match value.map(str::trim) {
        None | Some("") | Some("0") => false,
        Some(v) => !v.eq_ignore_ascii_case("false"),
    }
}

/// The app name shown in the window title. The one source for both the native
/// title and the page's `document.title`. Windows can't tell the app that it
/// came from a Store package flight, so a flight build is marked at build time
/// with `LUMINOUS_TEST_FLIGHT=1`.
pub(crate) fn window_app_name() -> &'static str {
    window_app_name_for(
        remote_devtools_enabled(),
        option_env!("LUMINOUS_TEST_FLIGHT") == Some("1"),
    )
}

fn window_app_name_for(remote_devtools: bool, test_flight: bool) -> &'static str {
    match (remote_devtools, test_flight) {
        (true, _) => "Luminous Debug",
        (false, true) => "Luminous Test Flight",
        (false, false) => "Luminous",
    }
}

/// Appends WebView2's Chrome DevTools Protocol remote-debugging switch to an
/// existing `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` value, without
/// duplicating it if already present. Mirrors `with_webview2_occlusion_disabled`
/// / `with_webview2_backgrounding_disabled`'s append-only pattern.
///
/// This is the Windows half of the opt-in remote-devtools channel gated by
/// `remote_devtools_enabled()`: with the port open, `http://localhost:<port>/json`
/// lists inspectable targets and each one's `devtoolsFrontendUrl` serves the
/// full Chrome DevTools UI (Console/DOM/Network) as a plain webpage, which an
/// agent without a GUI can load and read.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn with_webview2_remote_debugging(current: &str, port: u16) -> String {
    let flag = format!("--remote-debugging-port={}", port);
    if current.contains("--remote-debugging-port=") {
        return current.to_string();
    }
    if current.is_empty() {
        flag
    } else {
        format!("{} {}", current, flag)
    }
}

/// Polls for OS default output device changes while idle/paused so per-device
/// EQ and the pipeline popover stay in sync even before playback resumes.
fn spawn_device_eq_watcher(
    app_handle: tauri::AppHandle,
    audio: Arc<Mutex<AudioEngine>>,
    player: Arc<Mutex<Player>>,
) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            let new_device =
                crate::audio::with_audio(&audio, |engine| engine.refresh_default_device()).await;
            if let Some(device_name) = new_device {
                if let Some(app_state) = app_handle.try_state::<AppState>() {
                    if commands::equalizer::sync_device_equalizer(
                        &app_handle,
                        &app_state,
                        device_name,
                    )
                    .await
                    .is_some()
                    {
                        let p = player.lock().await;
                        let a = audio.lock().await;
                        let _ = app_handle.emit("audio-pipeline-changed", p.get_pipeline_info(&a));
                    }
                }
            }
        }
    });
}

/// Applies the saved per-device EQ state to a freshly-constructed `AudioEngine`,
/// returning the device name whose state was loaded.
fn restore_equalizer_from_db(db: &Database, audio_engine: &AudioEngine) -> String {
    let device_name = audio_engine.output_info().device_name;
    if let Ok(conn) = db.pool.get() {
        let state = crate::eq_store::load_device_state(&conn, &device_name);
        audio_engine.with_equalizer(|eq| eq.restore(&state));
    }
    device_name
}

/// Applies the saved audio output backend/device settings from app_state so
/// startup state matches what the user previously configured.
fn restore_audio_output_from_db(db: &Database, audio_engine: &AudioEngine) {
    let Ok(conn) = db.pool.get() else { return };
    let backend_str: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'audio_output_backend'",
            [],
            |row| row.get(0),
        )
        .ok();
    let device_id: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'audio_output_device_id'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .filter(|s: &String| !s.is_empty());

    let backend = backend_str
        .map(crate::commands::player::parse_audio_backend)
        .unwrap_or_default();

    let config = luminous_audio::AudioOutputConfig { backend, device_id };
    let _ = audio_engine.set_output_config(config);
}

/// Spawns the ~30 FPS visualizer loop that pushes `spectrum-data`,
/// `scope-data`, `detail-data` and `pcm-data` events to the frontend while
/// their feed is enabled and something is playing.
fn spawn_visualizer_loop(app_handle: tauri::AppHandle, audio: Arc<Mutex<AudioEngine>>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(33));
        // `Skip` keeps ticks on the 33 ms grid. `Delay` restarted the wait after
        // every late wake-up, which Windows' timer granularity makes routine,
        // and the rate fell to about 21 a second; the spectrogram's time axis
        // counts these frames (#2860).
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut is_minimized_or_hidden = false;
        let mut ticks_until_visibility_check: u32 = 0;
        loop {
            interval.tick().await;

            // When the main window is minimized or hidden, skip calculating spectrum and emitting IPC.
            // When minimized, Chromium disables compositor frame commits. Continuous Canvas2D drawing
            // would pile up uncommitted PaintOpBuffers in Skia, leading to severe memory ballooning
            // and an unresponsive renderer thread upon restore (#1052).
            //
            // `is_minimized()`/`is_visible()` block until the main (UI) thread answers, so they run
            // on the blocking pool — never on a Tokio worker, where waiting on a busy main thread
            // stalled other tasks queued behind this one (including MPRIS's D-Bus connect, which the
            // main thread was itself waiting on at startup) — and only every ~0.5s rather than on
            // every frame, which was ~60 main-thread round trips a second.
            if ticks_until_visibility_check == 0 {
                ticks_until_visibility_check = 15;
                let handle = app_handle.clone();
                is_minimized_or_hidden = tokio::task::spawn_blocking(move || {
                    handle
                        .get_webview_window("main")
                        .map(|w| {
                            w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true)
                        })
                        .unwrap_or(false)
                })
                .await
                .unwrap_or(false);
            }
            ticks_until_visibility_check -= 1;
            if is_minimized_or_hidden {
                continue;
            }

            // `{ bands, onset }`: the onset covers everything played since the
            // previous frame, so a tick skipped above only drops stale beats.
            // Each feed is on only while something shows it, so any of them
            // can be `None` while another runs.
            let (spectrum, scope, detail, pcm) = {
                let engine = audio.lock().await;
                (
                    engine.visualizer_frame(),
                    engine.scope_frame(),
                    engine.detail_frame(),
                    engine.pcm_frame(),
                )
            };
            if let Some(frame) = spectrum {
                let _ = app_handle.emit("spectrum-data", frame);
            }
            if let Some(frame) = scope {
                let _ = app_handle.emit("scope-data", frame);
            }
            if let Some(frame) = detail {
                let _ = app_handle.emit("detail-data", frame);
            }
            if let Some(frame) = pcm {
                let _ = app_handle.emit("pcm-data", frame);
            }
        }
    });
}

/// Spawns the 250ms playback-position tick loop: emits `playback-position`
/// while playing, and every 4th tick (~1s) persists position and mirrors it
/// to the OS media session — MPRIS2's Position property isn't push-updated
/// by souvlaki's D-Bus backend, so without this the seek bar would freeze at
/// the position from the last state transition (#80). SMTC interpolates its
/// own timeline, so this is a no-op cost there beyond the periodic refresh.
fn spawn_position_tick_loop(
    app_handle: tauri::AppHandle,
    audio: Arc<Mutex<AudioEngine>>,
    player: Arc<Mutex<Player>>,
) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(250));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut tick_counter: u32 = 0;
        loop {
            interval.tick().await;
            let (pos, state) = {
                let engine = audio.lock().await;
                (engine.current_position_nanosec(), engine.current_state())
            };
            if state == luminous_audio::EngineState::Playing {
                let mut p = player.lock().await;
                // `pos` is the audio engine's absolute position within the
                // current file; the UI and play-stats logic below both deal
                // in track-relative time (0 at the start of the song), which
                // only differs from `pos` for a CUE sheet track (#78) — for
                // a plain song `beginning_nanosec` is 0 and this is exact.
                let relative_pos = pos.saturating_sub(p.current_song_beginning_nanosec());
                if let Some(stats) = p.on_position_update(relative_pos) {
                    let _ = app_handle.emit("song-stats-changed", stats);
                }
                tick_counter = tick_counter.wrapping_add(1);
                if tick_counter.is_multiple_of(4) {
                    // Four 250 ms ticks of audible playback.
                    p.note_station_listening(1);
                    p.persist_position(pos);
                    let playback_snapshot = p.get_state().await;
                    crate::media_session::mirror_state(&app_handle, &playback_snapshot).await;
                }
                let _ = app_handle.emit(
                    "playback-position",
                    serde_json::json!({
                        "position_nanosec": relative_pos
                    }),
                );
            }
        }
    });
}

/// Registers global OS media-key shortcuts (play/pause, next/prev track,
/// volume up/down/mute) so they work even when Luminous isn't focused.
/// Registration failures (e.g. another app already owns a key) are
/// swallowed per-shortcut — Luminous just runs without that one shortcut.
fn register_media_shortcuts(app: &tauri::App) {
    let media_shortcuts = [
        "MediaPlayPause",
        "MediaTrackNext",
        "MediaTrackPrevious",
        "AudioVolumeUp",
        "AudioVolumeDown",
        "AudioVolumeMute",
    ];
    for shortcut_str in media_shortcuts {
        if let Err(err) = app
            .global_shortcut()
            .on_shortcut(shortcut_str, |app, shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }

                let key = shortcut.key;
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    let mut player = state.player.lock().await;
                    let result = match key {
                        Code::MediaPlayPause => {
                            let playback_state = player.get_state().await.state;
                            if playback_state == crate::models::PlayState::Playing {
                                player.pause().await
                            } else {
                                player.resume().await
                            }
                        }
                        Code::MediaTrackNext => {
                            if let Some(stats) = player.note_manual_skip() {
                                let _ = app_handle.emit("song-stats-changed", stats);
                            }
                            player.next_track().await
                        }
                        Code::MediaTrackPrevious => player.previous_track().await,
                        Code::AudioVolumeUp => {
                            let volume = player.get_state().await.volume;
                            player.set_volume((volume + 0.05).min(1.0)).await
                        }
                        Code::AudioVolumeDown => {
                            let volume = player.get_state().await.volume;
                            player.set_volume((volume - 0.05).max(0.0)).await
                        }
                        Code::AudioVolumeMute => {
                            let volume = player.get_state().await.volume;
                            if volume > 0.0 {
                                let mut volume_before_mute = state.volume_before_mute.lock().await;
                                *volume_before_mute = volume;
                                player.set_volume(0.0).await
                            } else {
                                let volume_before_mute = *state.volume_before_mute.lock().await;
                                player.set_volume(volume_before_mute.max(0.05)).await
                            }
                        }
                        _ => Ok(()),
                    };

                    if let Err(err) = result {
                        log::warn!("Failed to handle media key {:?}: {}", key, err);
                    } else {
                        let playback_state = player.get_state().await;
                        crate::media_session::mirror_state(&app_handle, &playback_state).await;
                        let _ = app_handle.emit("playback-state", playback_state);
                    }
                });
            })
        {
            log::debug!(
                "Global shortcut registration skipped for '{}': {}",
                shortcut_str,
                err
            );
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Without this, every log::info!/warn!/error! call across the backend
    // (including reconcile-failure diagnostics) is a silent no-op — `log`
    // is just a facade and needs a registered backend to actually emit
    // anywhere. `RUST_LOG` (standard env_logger override, e.g.
    // `RUST_LOG=debug` or per-module `RUST_LOG=luminous_lib::tags=debug`)
    // always wins when set. Otherwise `--verbose`/`-v` (or `LUMINOUS_VERBOSE=1`)
    // keeps every level for the whole run; without it, startup logs at `info`
    // so the terminal shows what's happening while the app comes up, then
    // drops to `warn`-and-up once `.setup()` finishes below — steady-state
    // chatter (e.g. the luminous-art:// protocol handler firing on every
    // cover art request) stays out of the terminal unless something breaks.
    let rust_log_explicit = std::env::var("RUST_LOG").is_ok();
    let verbose = std::env::var("LUMINOUS_VERBOSE").is_ok()
        || std::env::args().any(|a| a == "--verbose" || a == "-v");
    let default_filter = if verbose { "debug" } else { "info" };
    let mut logger_builder =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(default_filter));
    if !rust_log_explicit {
        // Malformed/spliced MP3s (common with ad-stitched podcasts, mp3-joiner
        // output, etc.) make symphonia's decoder start mid-bitstream, which it
        // handles by zeroing the affected granule and logging at `warn` — this
        // is already-recovered, inherent-to-the-source-file noise, not
        // something the user or Luminous can act on, so keep it out of the
        // logs unless someone explicitly asked for codec-level debugging via
        // `RUST_LOG`.
        logger_builder.filter_module("symphonia_bundle_mp3::layer3", log::LevelFilter::Error);
        // Same for lofty: its `warn`s ("MPEG: Using bitrate to estimate
        // duration", duplicate ID3v2 frames, empty MP4 atoms, ID3v2 in FLAC)
        // describe quirks it already recovered from, once per file per scan,
        // and never name the file. Real read failures come back as `Err`,
        // which Luminous logs itself with the path.
        logger_builder.filter_module("lofty", log::LevelFilter::Error);
    }
    logger_builder.init();
    ensure_pqc_tls_provider();

    // Opt-in remote-devtools channel for agents without a GUI (e.g. Claude
    // Code) to inspect the running webview — see `remote_devtools_enabled()`.
    // `WEBKIT_INSPECTOR_HTTP_SERVER` (not `WEBKIT_INSPECTOR_SERVER`, which
    // speaks WebKit's raw remote-inspector protocol over a websocket meant
    // for another WebKit-based inspector client) is the variant that serves
    // the Web Inspector frontend itself as plain HTTP, browsable from any
    // browser.
    #[cfg(target_os = "linux")]
    if remote_devtools_enabled() {
        std::env::set_var(
            "WEBKIT_INSPECTOR_HTTP_SERVER",
            format!("127.0.0.1:{}", remote_devtools_port()),
        );
    }

    // On Windows, Chromium's CalculateNativeWinOcclusion feature puts the
    // WebView2 rendering pipeline into a suspended/discarded state when the
    // window is minimized or occluded for a period of time. Upon restore,
    // WebView2 fails to resume/repaint, leaving a blank window. Disabling
    // native window occlusion calculation keeps the rendering context intact.
    #[cfg(target_os = "windows")]
    {
        crate::paths::isolate_webview_data();

        let key = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
        let current = std::env::var(key).unwrap_or_default();
        let current = with_webview2_occlusion_disabled(&current);
        let current = with_webview2_backgrounding_disabled(&current);
        let current = if remote_devtools_enabled() {
            with_webview2_remote_debugging(&current, remote_devtools_port())
        } else {
            current
        };
        std::env::set_var(key, current);
    }

    tauri::Builder::default()
        // Asynchronous so the file read happens off the main thread: on Windows
        // WebView2 a synchronous protocol handler runs on the UI thread, and
        // reading folder art from a slow or sleeping library drive would stall
        // the window (see `covermanager::serve_art_request`).
        .register_asynchronous_uri_scheme_protocol(
            "luminous-art",
            move |ctx, request, responder| {
                let covers_dir =
                    crate::paths::resolve_app_data_dir(ctx.app_handle()).join("covers");
                let uri = request.uri().to_string();
                tauri::async_runtime::spawn_blocking(move || {
                    responder.respond(crate::covermanager::serve_art_request(&covers_dir, &uri));
                });
            },
        )
        // Decrypted add-on overlay assets, served from memory only (#1413).
        .register_asynchronous_uri_scheme_protocol(
            "luminous-addon",
            move |_ctx, request, responder| {
                let uri = request.uri().to_string();
                tauri::async_runtime::spawn_blocking(move || {
                    responder.respond(luminous_addons::serve_request(&uri));
                });
            },
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin({
            let window_state = tauri_plugin_window_state::Builder::default().with_state_flags(
                tauri_plugin_window_state::StateFlags::all()
                    & !tauri_plugin_window_state::StateFlags::VISIBLE,
            );
            match crate::paths::isolated_window_state_file() {
                Some(file) => window_state.with_filename(file),
                None => window_state,
            }
            .build()
        })
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // `MacosLauncher::LaunchAgent` is required by the plugin's cross-platform
        // API but inert on the platforms Luminous actually ships (Windows/Linux) —
        // it only takes effect on a macOS build, which this project doesn't target.
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(build_prevent_default_plugin())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            tray::restore_main_window(app);

            // A file association (or `luminous <file>` invocation) launched a
            // second instance; forward the opened paths to the running app.
            let opened_paths = parse_open_file_args(&args);

            if !opened_paths.is_empty() {
                let _ = app.emit("open-file-request", opened_paths);
            }
        }))
        .setup(move |app| {
            let app_data_dir = crate::paths::resolve_app_data_dir(app);
            diagnostics::install_panic_hook(app_data_dir.clone());
            webview_recovery::setup_webview_recovery(app.handle(), &app_data_dir);

            let db = Arc::new(
                Database::new(app_data_dir.clone()).expect("failed to initialize database"),
            );
            // A database a newer build changed incompatibly (`db::Break`) is
            // never written to: SQLite refuses it, and nothing below that
            // exists only to write (scans, background reads, sync schedulers,
            // reconcilers, sidecar files) is started.
            let writable = db.access.is_full();

            // Read the settings files before anything reads a setting.
            if writable {
                let files = Arc::new(settings_files::SettingsFiles::new(&app_data_dir));
                match db.pool.get().map_err(anyhow::Error::from) {
                    Ok(conn) => {
                        if let Err(e) = files.sync(&conn) {
                            log::error!("Couldn't read the settings files: {e:#}");
                        }
                    }
                    Err(e) => log::error!("Couldn't read the settings files: {e:#}"),
                }
                app.manage(files);
            }

            // Before anything reads a saved sign-in or holds another database
            // connection (#3406). Runs synchronously so migrating plaintext
            // columns can't race a concurrent `secrets::write`, and so the
            // one-time `VACUUM; PRAGMA wal_checkpoint(TRUNCATE);` runs without
            // write-lock contention or skipped WAL truncation.
            if crate::paths::resolve_app_data_dir_info(app).is_portable {
                secrets::keep_in_database();
            } else if writable {
                let migrated = db.pool.get().map_err(anyhow::Error::from).and_then(|conn| {
                    if secrets::migrate(&conn)? {
                        onedrive::backup::discard_staged_upload(&conn, &app_data_dir);
                    }
                    Ok(())
                });
                if let Err(e) = migrated {
                    log::warn!("Couldn't finish moving saved sign-ins: {e}");
                }
            }

            // Portable mode (#1403): watched folders on the executable's own
            // drive follow it to a new drive letter. Runs before the player,
            // playlists, watcher and sidecar read any library path.
            if crate::paths::resolve_app_data_dir_info(app).is_portable {
                if let Some(volume) = crate::paths::detect_executable_base_dir()
                    .and_then(|dir| collection::relocate::volume_root(&dir))
                {
                    match db.pool.get().map_err(anyhow::Error::from).and_then(|conn| {
                        collection::relocate::relink_portable_volume(&conn, &volume)
                    }) {
                        Ok(relinked) => {
                            for (from, to) in relinked {
                                log::info!("Portable drive moved: re-linked {from} to {to}");
                            }
                        }
                        Err(e) => log::error!("Portable drive re-link failed: {e:#}"),
                    }
                }
            }

            // Graceful Store (MSIX) update handling (#744): register for
            // Restart Manager-driven relaunch, and fire a one-time "app
            // updated" OS notification if the previous launch's persisted
            // version differs from this one.
            #[cfg(target_os = "windows")]
            {
                restart_manager::register_for_restart();

                let info = crate::install_format::detect_install_format();
                if let Ok(conn) = db.pool.get() {
                    let stored: Option<String> = conn
                        .query_row(
                            "SELECT value FROM app_state WHERE key = 'launched_version'",
                            [],
                            |row| row.get(0),
                        )
                        .ok();
                    let current = env!("CARGO_PKG_VERSION");
                    log::debug!(
                        "MSIX update-notification check: format={:?} stored={:?} current={:?}",
                        info.format,
                        stored,
                        current
                    );
                    if restart_manager::should_notify_update(
                        &info.format,
                        stored.as_deref(),
                        current,
                    ) {
                        restart_manager::show_update_notification(
                            current,
                            restart_manager::load_update_template(&conn).as_deref(),
                        );
                    }
                }
            }

            // Song locations are opened through `media_source`, which signs
            // `subsonic://` paths into stream URLs (#1163) and adds saved
            // WebDAV credentials (#1492) at open time.
            let audio_engine =
                AudioEngine::with_source_opener(media_source::opener(Arc::clone(&db)));
            audio_engine.set_silent_output(std::env::var_os("LUMINOUS_SILENT_AUDIO").is_some());
            restore_audio_output_from_db(&db, &audio_engine);
            let initial_eq_device = restore_equalizer_from_db(&db, &audio_engine);

            let visualizer_feeds = audio_engine.visualizer_feeds();
            let audio = Arc::new(Mutex::new(audio_engine));

            let minimize_to_tray = Arc::new(std::sync::atomic::AtomicBool::new(false));
            if let Ok(conn) = db.pool.get() {
                if let Ok(value) = conn.query_row(
                    "SELECT value FROM app_state WHERE key = 'minimize_to_tray'",
                    [],
                    |row| row.get::<_, String>(0),
                ) {
                    minimize_to_tray.store(value == "true", std::sync::atomic::Ordering::Relaxed);
                }
            }

            let remote_streaming_active = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let player = Arc::new(Mutex::new(Player::new(Arc::clone(&db), Arc::clone(&audio))));
            let scrobbler = Arc::new(scrobbler::ScrobblerManager::new(Arc::clone(&db)));
            if writable {
                scrobbler.trigger_flush();
            }
            {
                let mut p = player.blocking_lock();
                p.set_scrobbler(Arc::clone(&scrobbler));
                p.set_remote_streaming_indicator(Arc::clone(&remote_streaming_active));
            }
            let volume_before_mute = Arc::new(Mutex::new(1.0));

            let manager = PlaylistManager::new(Arc::clone(&db)).expect("failed to init playlists");
            // Bootstrap the built-in Queue before the window loads, so the
            // frontend can treat its existence as a guarantee rather than a
            // condition to re-check at every call site.
            if let Err(e) = manager.queue() {
                log::error!("Failed to bootstrap Queue playlist: {e}");
            }
            if let Ok(conn) = db.pool.get() {
                if let Err(e) = pins::init_default_pins(&conn) {
                    log::error!("Failed to initialize default pinned items: {e}");
                }
            }
            let playlists = Arc::new(Mutex::new(manager));

            let self_writes = Arc::new(collection::SelfWriteTracker::new());

            // Edits to playlists kept in sync with a file in a library
            // folder are written there in the background (#2280).
            if writable {
                playlist::file_sync::start(app.handle(), Arc::clone(&db), &playlists);
            }

            let cover_manager = Arc::new(
                CoverManager::new(Arc::clone(&db), crate::paths::resolve_app_data_dir(app))
                    .with_self_writes(Arc::clone(&self_writes)),
            );

            // Spawn real-time visualizer spectrum emission loop (Tokio)
            spawn_visualizer_loop(app.handle().clone(), Arc::clone(&audio));
            spawn_device_eq_watcher(
                app.handle().clone(),
                Arc::clone(&audio),
                Arc::clone(&player),
            );

            // Spawn Tokio/UI stall watchdog — see #1002.
            stall_monitor::spawn();

            let args: Vec<String> = std::env::args().collect();
            let startup_path = parse_open_file_args(&args).into_iter().next();

            let watcher = Arc::new(collection::FolderWatch::default());

            // SMTC needs an HWND on Windows to register for our window (#576).
            #[cfg(target_os = "windows")]
            let media_hwnd: Option<*mut std::ffi::c_void> = app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0);
            #[cfg(not(target_os = "windows"))]
            let media_hwnd: Option<*mut std::ffi::c_void> = None;

            let media_session = media_session::spawn(app.handle().clone(), media_hwnd);

            let watcher_paused = Arc::new(std::sync::atomic::AtomicU32::new(0));
            let onedrive = Arc::new(onedrive::OneDriveManager::new());
            onedrive.set_app_handle(app.handle().clone());
            let onedrive_backup = Arc::new(onedrive::backup::BackupCoordinator::new());
            let onedrive_sync = Arc::new(onedrive::sync::SyncCoordinator::new());
            let device_monitor = Arc::new(devices::DeviceMonitor::new());
            let transcoder = Arc::new(luminous_transcode::Transcoder::new(
                crate::paths::resolve_cache_dir(app).join("transcode"),
            ));
            let device_sync = Arc::new(devices::sync::DeviceSync::new(
                device_monitor.clone(),
                transcoder.clone(),
                Arc::clone(&db),
                Arc::new(commands::devices::AppEvents(app.handle().clone())),
                Arc::new(devices::sync::worker::SystemClock),
            ));

            let position_saver = player.blocking_lock().position_saver();
            let state = AppState {
                position_saver,
                db,
                audio,
                visualizer_feeds,
                player,
                volume_before_mute,
                playlists,
                cover_manager,
                watcher,
                watcher_paused,
                self_writes,
                startup_file: Mutex::new(startup_path),
                media_session,
                minimize_to_tray,
                scrobbler,
                onedrive,
                onedrive_backup,
                onedrive_sync,
                remote_auto_sync: Arc::new(remote_scheduler::AutoSyncScheduler::new()),
                hierarchy_sidecar: Arc::new(hierarchy_sidecar::HierarchySidecar::new()),
                addons: commands::addons::build_manager(app.handle()),
                remote_streaming_active,
                mass_removal_registry: Arc::new(parking_lot::Mutex::new(
                    collection::MassRemovalRegistry::new(),
                )),
                devices: device_monitor,
                transcoder,
                device_sync,
                active_eq_device: Arc::new(parking_lot::Mutex::new(initial_eq_device)),
                similar_artists: Arc::new(similar_artists::SimilarArtistsCache::new()),
                mixes: Arc::new(mixes::MixCache::new()),
            };

            if writable {
                crate::collection::library_folders_changed(app.handle().clone(), &state);
            }

            {
                use tauri::Listener;
                let mixes_cache = Arc::clone(&state.mixes);
                app.listen("library-changed", move |_| {
                    mixes_cache.expire();
                });
            }

            // Everything that reads library files in the background, on one
            // thread that waits for the library to settle and yields to scans
            // (#2160). Readers take turns in this order: loudness first, since
            // it affects playback when normalization is on.
            if writable {
                let handle = app.handle();
                let db = &state.db;
                let (reprobe_app, reprobe_db) = (handle.clone(), Arc::clone(db));
                let (keys_app, keys_db) = (handle.clone(), Arc::clone(db));
                crate::background_reads::BackgroundReadRunner::new(
                    Arc::clone(db),
                    vec![
                        // EBU R128 loudness (#77)
                        Box::new(crate::loudness::LoudnessReader::new(
                            handle.clone(),
                            Arc::clone(db),
                        )),
                        // Tempo/key for tracks lacking those tags (#1943)
                        Box::new(crate::musical::MusicalReader::new(
                            handle.clone(),
                            Arc::clone(db),
                        )),
                        // Lossless provenance (#1373, epic #1441)
                        Box::new(crate::provenance::ProvenanceReader::new(
                            handle.clone(),
                            Arc::clone(db),
                        )),
                        // Audio integrity (#1938, epic #1441)
                        Box::new(crate::curation::IntegrityReader::new(
                            handle.clone(),
                            Arc::clone(db),
                        )),
                        // Cross-machine sync_key audio stream hash (#2798)
                        Box::new(crate::sync_key::AudioHashReader::with_app(
                            Arc::clone(db),
                            handle.clone(),
                        )),
                    ],
                )
                // Correct the codec of tracks scanned when it came from the extension (#1866).
                .once_settled(move || {
                    crate::collection::reprobe_codecs_and_announce(&reprobe_app, &reprobe_db)
                })
                // Key remote songs scanned before sync keys existed (#2965).
                .once_settled(move || {
                    crate::sync_key::backfill_remote_and_announce(&keys_app, &keys_db)
                })
                .spawn();
            }

            app.manage(state);
            let managed_state = app.state::<AppState>();

            managed_state
                .onedrive
                .set_database(Arc::clone(&managed_state.db));

            // Streaming from OneDrive only reads, so it stays installed.
            onedrive::stream::install(managed_state.onedrive.graph().clone());

            if writable {
                managed_state
                    .devices
                    .spawn(app.handle().clone(), Arc::clone(&managed_state.db));

                settings_files::spawn_saver(app.handle().clone(), Arc::clone(&managed_state.db));

                // Start each enabled remote server's periodic auto-sync timer (WebDAV #1082, OpenSubsonic #1162).
                managed_state.remote_auto_sync.start_all_from_db(
                    app.handle().clone(),
                    Arc::clone(&managed_state.db),
                    Arc::clone(&managed_state.cover_manager),
                );

                onedrive::music_source::spawn_scheduler(
                    app.handle().clone(),
                    Arc::clone(&managed_state.db),
                    Arc::clone(&managed_state.onedrive),
                    Arc::clone(&managed_state.cover_manager),
                );
                onedrive::backup::spawn_scheduler(
                    app.handle().clone(),
                    Arc::clone(&managed_state.db),
                    Arc::clone(&managed_state.onedrive),
                    Arc::clone(&managed_state.audio),
                    Arc::clone(&managed_state.onedrive_backup),
                );
                onedrive::sync::spawn_scheduler(
                    app.handle().clone(),
                    Arc::clone(&managed_state.db),
                    Arc::clone(&managed_state.onedrive),
                    Arc::clone(&managed_state.onedrive_sync),
                );

                // Self-healing sidecar artwork sweep resume (#1274): if the user has
                // opt-in folder artwork enabled, resume sweeping any un-exported cached
                // covers or artist images in the background.
                covermanager::resume_pending_sweep(app.handle(), &managed_state);
            }

            // Spawn position tick loop (Tokio). Spawned after app.manage()
            // above since it calls media_session::mirror_state(), which
            // reaches into app.state::<AppState>() — doing this before
            // manage() panics ("state() called before manage()") if a tick
            // fires that early.
            spawn_position_tick_loop(
                app.handle().clone(),
                Arc::clone(&managed_state.audio),
                Arc::clone(&managed_state.player),
            );

            // Spawn event receiver loop (OS thread). Spawned after
            // app.manage() for the same reason as the tick loop above — its
            // handler also reaches app.state::<AppState>() via
            // media_session::mirror_state().
            playback_events::spawn(
                app.handle().clone(),
                Arc::clone(&managed_state.audio),
                Arc::clone(&managed_state.player),
                Arc::clone(&managed_state.scrobbler),
            );

            // Spawn loopback HTTP bridge server for assistant and MCP playback control
            crate::bridge::spawn_bridge_server(app.handle().clone());

            if let Err(e) = tray::init(app) {
                log::warn!("Failed to initialize system tray: {e}");
            }

            #[cfg(target_os = "windows")]
            taskbar::init(app);

            register_media_shortcuts(app);

            if writable {
                playlist::start_reconcile(app.handle(), &managed_state);
                tags::start_reconcile(app.handle(), &managed_state);
                // Registered after `tags::start_reconcile` so a reconcile it
                // triggers writes back through the attached sidecar.
                hierarchy_sidecar::spawn_init(app.handle(), &managed_state);
            }

            // Startup is done: everything above (DB/migrations, playlist
            // bootstrap, watcher, tray, bridge server) has had a chance to
            // log at `info`. Drop to `warn`-and-up for the rest of the run
            // unless the user asked for full verbosity via `RUST_LOG` or
            // `--verbose`/`LUMINOUS_VERBOSE`.
            if !rust_log_explicit && !verbose {
                log::set_max_level(log::LevelFilter::Warn);
            }

            Ok(())
        })
        // Instrumented so stall warnings can name the commands around them (#1002).
        .invoke_handler(stall_monitor::instrument(tauri::generate_handler![
            // Collection commands
            commands::collection::scan_directories,
            commands::collection::rescan_songs,
            commands::collection::prune_missing_songs,
            commands::collection::get_pending_mass_removals,
            commands::collection::resolve_mass_removal,
            commands::collection::add_directory,
            commands::collection::quick_start_folder,
            commands::collection::remove_directory,
            commands::collection::relocate_directory,
            commands::collection::get_directories,
            commands::collection::get_suggested_library_folders,
            commands::collection::dismiss_library_folder_suggestion,
            commands::collection::reset_library_folder_suggestion_dismissals,
            commands::collection::get_library_folder_suggestions_hidden,
            commands::collection::set_library_folder_suggestions_hidden,
            commands::collection::update_directory_metadata,
            commands::collection::get_library_stats,
            commands::collection::search_songs,
            commands::collection::get_library_snapshot,
            commands::collection::get_songs,
            commands::collection::finish_scan,
            commands::collection::get_songs_by_ids,
            commands::collection::get_songs_by_album,
            commands::collection::get_songs_by_artist,
            commands::collection::get_compilations_by_artist,
            commands::collection::get_top_artists,
            commands::collection::get_favourite_songs,
            commands::collection::get_recently_added_songs,
            commands::collection::get_most_played_songs,
            commands::collection::get_recently_played,
            commands::collection::get_recently_played_songs,
            commands::collection::clear_play_history,
            commands::collection::get_recently_added,
            commands::collection::get_featured_albums,
            commands::collection::get_top_albums,
            commands::collection::get_artist_profile,
            commands::collection::set_artist_profile,
            commands::collection::get_all_artist_profiles,
            commands::collection::get_album_profile,
            commands::collection::set_album_profile,
            commands::collection::get_all_album_profiles,
            commands::collection::open_artist_bio_file,
            commands::collection::read_artist_bio_file,
            commands::collection::open_album_bio_file,
            commands::collection::read_album_bio_file,
            commands::collection::retrieve_album_details,
            commands::collection::retrieve_artist_details,
            commands::collection::retrieve_artist_image,
            commands::collection::retrieve_album_art,
            commands::collection::sweep_artwork_to_folders,
            commands::collection::has_fanart_env_key,
            commands::collection::get_fanart_key_status,
            commands::collection::validate_fanart_api_key,
            commands::collection::get_artist_tags_overview,
            commands::collection::set_songs_not_included,
            commands::collection::get_songs_missing_musicbrainz_id,
            commands::collection::get_songs_missing_metadata,
            // Curation commands (#1586, #1678, #1938, #2560)
            commands::curation::get_curation_overview,
            commands::curation::get_duplicate_track_groups,
            commands::curation::resolve_duplicate_group,
            commands::curation::get_corrupt_tracks,
            commands::curation::get_song_integrity,
            commands::curation::verify_library_integrity,
            commands::curation::dismiss_audio_issues,
            commands::curation::undismiss_audio_issues,
            commands::curation::reverify_audio_issues,
            commands::curation::fix_audio_issues,
            commands::curation::trash_audio_issue_files,
            // Playback commands
            commands::player::play_song,
            commands::player::play_songs,
            commands::player::play_playlist_item,
            commands::player::play_playlist_item_by_uuid,
            commands::player::open_and_play,
            commands::player::get_startup_file,
            commands::player::get_supported_extensions,
            commands::player::add_songs_to_queue,
            commands::player::add_paths_to_queue,
            commands::player::is_shift_key_held,
            commands::player::pause,
            commands::player::resume,
            commands::player::stop,
            commands::player::next_track,
            commands::player::previous_track,
            commands::player::seek_to,
            commands::player::set_volume,
            commands::player::set_playback_speed,
            commands::player::set_volume_safety,
            commands::player::get_playback_state,
            commands::player::refresh_playback_queue,
            commands::player::set_shuffle_mode,
            commands::player::set_repeat_mode,
            commands::player::set_auto_continue,
            commands::player::get_audio_pipeline_info,
            commands::player::get_audio_output_devices,
            commands::player::get_audio_output_settings,
            commands::player::set_audio_output_settings,
            commands::player::open_asio_control_panel,
            // Pinned Home shelf commands (#222)
            commands::pins::pin_item,
            commands::pins::unpin_item,
            commands::pins::get_pinned_items,
            commands::pins::reorder_pinned_items,
            // Social share card export (#97)
            commands::share::save_share_card_image,
            commands::share::copy_share_card_image,
            // Playlist commands
            commands::playlist::validate_playlist_name,
            commands::playlist::create_playlist,
            commands::playlist::delete_playlist,
            commands::playlist::rename_playlist,
            commands::playlist::reorder_playlists,
            commands::playlist::get_playlists,
            commands::playlist::sync_all_auto_playlists,
            commands::playlist::get_songs_by_decade,
            commands::playlist::get_songs_by_bpm,
            commands::playlist::get_songs_by_artist_tag,
            commands::playlist::get_songs_by_artist_country,
            commands::playlist::get_playlists_by_artist,
            commands::playlist::get_playlist_tracks,
            commands::playlist::set_playlist_sort,
            commands::playlist::move_playlist_items,
            commands::playlist::set_playlist_size_limit,
            commands::playlist::get_playlist_size_fit,
            commands::playlist::add_to_playlist,
            commands::playlist::remove_from_playlist,
            commands::playlist::deduplicate_playlist,
            commands::playlist::relink_missing_playlist_items,
            commands::playlist::clear_playlist,
            commands::playlist::undo_playlist,
            commands::playlist::redo_playlist,
            commands::playlist::import_playlist,
            commands::playlist::export_playlist,
            commands::playlist::resolve_playlist_file_conflict,
            commands::playlist::set_playlist_population_mode,
            commands::playlist::set_playlist_dynamic_spec,
            commands::playlist::set_playlist_dynamic_config,
            commands::playlist::refresh_auto_playlist,
            commands::playlist::refresh_all_auto_playlists,
            commands::playlist::start_radio,
            commands::playlist::get_radio_songs,
            // Mixes commands
            commands::mixes::get_mixes,
            commands::mixes::get_mix_songs,
            commands::mixes::save_mix_as_playlist,
            commands::mixes::remove_mix_songs,
            commands::mixes::reorder_mix_songs,
            // Cover Art commands
            commands::cover::get_cover_art_uri,
            commands::cover::set_custom_cover_art,
            commands::cover::clear_custom_cover_art,
            commands::cover::get_custom_covers,
            commands::cover::get_custom_cover_art,
            commands::cover::fetch_remote_cover,
            commands::cover::get_extended_artwork_for_song,
            commands::cover::get_extended_artwork_for_artist,
            commands::cover::open_artwork_path,
            // Visualizer commands
            commands::visualizer::get_waveform_data,
            commands::visualizer::get_band_waveform_data,
            commands::visualizer::set_visualizer_feed,
            commands::shader_presets::list_shader_presets,
            commands::shader_presets::read_shader_preset,
            commands::shader_presets::open_shader_preset_folder,
            // Equalizer commands
            commands::equalizer::get_active_output_device_name,
            commands::equalizer::get_equalizer_state,
            commands::equalizer::apply_equalizer_config,
            commands::equalizer::get_parametric_response,
            commands::equalizer::get_eq_preset_previews,
            commands::equalizer::reset_parametric_bands,
            commands::equalizer::load_equalizer_preset,
            commands::equalizer::list_eq_presets,
            commands::equalizer::save_eq_user_preset,
            commands::equalizer::import_parametric_profile,
            commands::equalizer::read_eq_profile_file,
            commands::equalizer::export_parametric_profile,
            commands::equalizer::rename_eq_user_preset,
            commands::equalizer::delete_eq_user_preset,
            // Loudness normalization commands
            commands::loudness::get_loudness_settings,
            commands::loudness::set_loudness_settings,
            commands::loudness::get_loudness_analysis_progress,
            // Lossless audio provenance commands (#1373)
            commands::provenance::get_song_provenance,
            commands::provenance::get_provenance_verdicts,
            commands::provenance::analyze_song_provenance,
            commands::provenance::analyze_songs_provenance,
            // Lyrics commands
            commands::lyrics::get_lyrics,
            commands::lyrics::save_lyrics,
            commands::lyrics::set_instrumental,
            commands::lyrics::get_lyrics_offset,
            commands::lyrics::set_lyrics_offset,
            // Metadata blocklist commands (#1581)
            commands::metadata_blocklist::reject_song_lyrics,
            commands::metadata_blocklist::reject_album_cover,
            commands::metadata_blocklist::list_metadata_rejections,
            commands::metadata_blocklist::unblock_metadata_rejection,
            commands::metadata_blocklist::clear_metadata_rejections,
            // Details pane context enrichment (#23)
            commands::context::get_song_context,
            commands::context::get_artist_events,
            commands::context::is_context_enrichment_enabled,
            commands::context::set_online_enabled,
            commands::discover::get_discover_recommendations,
            commands::discover::get_artist_discover_recommendations,
            commands::discover::set_discover_feedback,
            commands::fresh_releases::get_artist_fresh_releases,
            commands::fresh_releases::dismiss_fresh_release,
            // Tag Editor commands
            commands::tageditor::get_song_details,
            commands::tageditor::describe_musical_key,
            commands::tageditor::get_musical_analysis_progress,
            commands::settings::get_sync_key_hash_progress,
            commands::tageditor::get_file_song_details,
            commands::tageditor::save_song_tags,
            commands::tageditor::save_file_tags,
            commands::tageditor::save_album_tags,
            commands::tageditor::save_batch_file_tags,
            commands::tageditor::get_song_tag_history,
            commands::tageditor::clear_song_tag_history,
            commands::tageditor::restore_tag_history,
            commands::tageditor::clear_song_cover_art,
            commands::tageditor::clear_album_cover_art,
            commands::tageditor::open_song_folder,
            commands::tageditor::preview_tag_cleanup,
            commands::tageditor::cancel_tag_cleanup,
            commands::tageditor::apply_tag_cleanup,
            // MusicBrainz Picard bridge commands (#367)
            commands::picard::open_in_picard,
            commands::picard::open_paths_in_picard,
            commands::picard::get_picard_path,
            // FFmpeg status command (#2568)
            commands::ffmpeg::get_ffmpeg_status,
            // Genre/tag browsing commands (#224) — read the existing
            // songs.genre column above; editing goes through save_song_tags.
            commands::tags::get_songs_by_tag,
            commands::tags::get_tags_overview,
            commands::tags::get_songs_by_curated_tag,
            commands::tags::get_songs_without_genre,
            commands::tags::get_languages_overview,
            commands::tags::get_songs_by_language,
            // Persisted Genres curation hierarchy (#545)
            commands::tags::get_tag_hierarchy,
            commands::tags::get_genre_aliases,
            commands::tags::set_genre_alias,
            commands::tags::remove_genre_alias,
            commands::tags::set_tag_group_color,
            commands::tags::reparent_tag,
            commands::tags::promote_tag,
            commands::tags::demote_group_to_child,
            commands::tags::reorder_tag_in_group,
            commands::tags::merge_tags,
            commands::tags::delete_tags,
            // Persisted Artist Tags curation hierarchy (#1105)
            commands::tags::get_artist_tag_hierarchy,
            commands::tags::find_artist_tag_near_duplicates,
            commands::tags::set_artist_group_color,
            commands::tags::reparent_artist_tag,
            commands::tags::promote_artist_tag,
            commands::tags::demote_artist_group_to_child,
            commands::tags::reorder_artist_tag_in_group,
            commands::tags::create_artist_tag_group,
            commands::tags::merge_artist_tags,
            commands::tags::merge_artist_tag_spellings,
            commands::tags::delete_artist_tags,
            commands::tags::get_default_library,
            commands::tags::set_default_library,
            // Theme commands (#165)
            commands::addons::refresh_addons,
            commands::addons::acquire_addon,
            commands::theme::import_theme,
            commands::theme::export_theme,
            // Settings commands
            commands::settings::set_app_setting,
            commands::settings::get_settings_file_problems,
            commands::settings::open_default_apps_settings,
            commands::settings::get_all_app_settings,
            commands::settings::get_ui_preferences,
            commands::settings::set_ui_preferences,
            commands::settings::get_commit_hash,
            commands::settings::get_audio_setting_ranges,
            commands::settings::get_db_schema_status,
            commands::settings::get_fade_settings,
            commands::settings::set_fade_settings,
            commands::settings::set_native_labels,
            commands::settings::get_minimize_to_tray_enabled,
            commands::settings::set_minimize_to_tray_enabled,
            commands::settings::get_autostart_enabled,
            commands::settings::set_autostart_enabled,
            commands::diagnostics::log_frontend_error,
            commands::diagnostics::export_diagnostics,
            commands::diagnostics::prepare_problem_report,
            commands::diagnostics::get_environment_line,
            commands::diagnostics::get_data_directory_info,
            install_format::get_install_format,
            commands::updates::fetch_release_highlights,
            // Scrobbler commands (#83, #1954)
            commands::scrobbler::get_scrobbler_settings,
            commands::scrobbler::set_scrobbler_settings,
            commands::scrobbler::validate_listenbrainz_token,
            commands::scrobbler::get_scrobble_cache_status,
            commands::scrobbler::flush_scrobble_cache,
            commands::scrobbler::toggle_scrobble_pause,
            commands::scrobbler::sync_ratings_to_listenbrainz,
            commands::scrobbler::get_discord_status,
            commands::scrobbler::set_lastfm_credentials,
            commands::scrobbler::lastfm_credentials_configured,
            commands::scrobbler::start_lastfm_login,
            commands::scrobbler::finish_lastfm_login,
            commands::scrobbler::disconnect_lastfm,
            // MusicBrainz OAuth commands (#1388)
            // Microsoft OneDrive commands (#2822, #2823)
            commands::onedrive::onedrive_status,
            commands::onedrive::onedrive_sign_in,
            commands::onedrive::onedrive_ensure_scope,
            commands::onedrive::onedrive_sign_out,
            commands::onedrive::onedrive_music_folders,
            commands::onedrive::onedrive_browse_folders,
            commands::onedrive::onedrive_add_music_folder,
            commands::onedrive::onedrive_remove_music_folder,
            commands::onedrive::onedrive_update_music_folder,
            commands::onedrive::onedrive_item_folders,
            commands::onedrive::onedrive_sync_music,
            commands::onedrive::onedrive_music_syncing,
            commands::onedrive::onedrive_backup_status,
            commands::onedrive::onedrive_set_backup_enabled,
            commands::onedrive::onedrive_backup_now,
            commands::onedrive::onedrive_list_backups,
            commands::onedrive::onedrive_restore_backup,
            commands::onedrive::onedrive_get_restore_suggestions,
            commands::onedrive::onedrive_apply_restore_suggestions,
            commands::onedrive::onedrive_dismiss_restore_suggestions,
            commands::onedrive::onedrive_set_machine_nickname,
            commands::onedrive::onedrive_sync_status,
            commands::onedrive::onedrive_set_sync_enabled,
            commands::onedrive::onedrive_sync_now,
            commands::onedrive::sync_list_suggested_folders,
            commands::onedrive::sync_dismiss_suggested_folder,
            commands::onedrive::onedrive_sync_setup_summary,
            commands::onedrive::onedrive_set_sync_walkthrough_dismissed,
            // Stats commands
            commands::stats::set_song_rating,
            commands::stats::set_song_loved,
            commands::stats::set_album_rating,
            commands::stats::get_stats_summary,
            commands::stats::get_listening_activity,
            commands::stats::get_stats_exclusions,
            commands::stats::set_stats_excluded,
            // Organizer commands
            commands::organizer::preview_organize,
            commands::organizer::expand_template_samples,
            commands::organizer::apply_organize,
            commands::organizer::get_organize_config,
            commands::organizer::set_organize_config,
            // WebDAV commands (#682)
            commands::subsonic::list_subsonic_servers,
            commands::subsonic::save_subsonic_server,
            commands::subsonic::delete_subsonic_server,
            commands::subsonic::test_subsonic_connection,
            commands::subsonic::get_subsonic_auth_support,
            commands::subsonic::check_subsonic_connection,
            commands::subsonic::sync_subsonic_server,
            commands::webdav::list_webdav_servers,
            commands::webdav::save_webdav_server,
            commands::webdav::delete_webdav_server,
            commands::webdav::test_webdav_connection,
            commands::webdav::check_webdav_connection,
            commands::webdav::sync_webdav_server,
            // Radio Browser station directory commands (#2003)
            commands::radio_directory::get_radio_directory_status,
            commands::radio_directory::sync_radio_directory,
            commands::radio_directory::query_radio_directory,
            commands::radio_directory::search_stations,
            commands::radio_directory::get_radio_directory_station,
            commands::radio_directory::get_radio_directory_facets,
            commands::radio_directory::materialize_radio_station,
            commands::radio_directory::report_radio_station_click,
            commands::radio_directory::save_radio_station,
            commands::radio_directory::unsave_radio_station,
            commands::radio_directory::add_custom_radio_station,
            commands::radio_directory::update_custom_radio_station,
            commands::radio_directory::test_radio_station_url,
            commands::radio_directory::import_custom_radio_stations,
            commands::radio_directory::get_saved_radio_stations,
            commands::radio_directory::reorder_saved_stations,
            commands::radio_directory::get_recent_radio_stations,
            commands::radio_directory::get_top_radio_stations,
            commands::radio_directory::get_radio_playlist_ids,
            commands::radio_directory::get_radio_stations_by_uuids,
            commands::radio_directory::play_radio_station,
            commands::radio_directory::get_radio_station_list_tags,
            commands::radio_directory::create_manual_station_list,
            commands::radio_directory::create_radio_station_list,
            commands::radio_directory::update_radio_station_list,
            // Portable device commands (#835)
            commands::devices::get_connected_devices,
            commands::files::list_file_sources,
            commands::files::resolve_display_path,
            commands::files::list_source_dir,
            commands::files::get_source_songs,
            commands::files::get_source_folder_rule,
            commands::files::locate_song_in_files,
            commands::files::locate_album_in_files,
            commands::files::search_source_folders,
            commands::files::scan_source_folder,
            commands::files::open_source_file,
            commands::devices::update_device_profile,
            commands::devices::eject_device,
            commands::devices::get_device_storage_usage,
            commands::devices::delete_device_files,
            commands::devices::get_transcode_capabilities,
            commands::devices::get_conversion_target,
            commands::devices::preview_device_path,
            commands::devices::get_device_sync_state,
            commands::devices::preview_device_sync,
            commands::devices::get_device_sync_items,
            commands::devices::start_device_sync,
            commands::devices::cancel_device_sync,
            // Window & Miniplayer commands
            commands::window::window_app_name,
            commands::window::first_run_skipped,
            commands::window::geometry_capture_supported,
            commands::window::enter_miniplayer_mode,
            commands::window::exit_miniplayer_mode,
            commands::window::move_window_to_preset,
            commands::window::get_window_geometry,
            commands::window::set_window_size,
            commands::window::get_window_scale,
            commands::window::webview_gpu_compositing,
            commands::window::start_window_drag,
            commands::window::start_window_resize,
        ]))
        .build(tauri::generate_context!())
        .expect("error while running Luminous")
        .run(|app, event| {
            // The position is saved in the background; don't quit ahead of it.
            if matches!(event, tauri::RunEvent::Exit) {
                settings_files::save_on_exit(app);
                if let Some(state) = app.try_state::<AppState>() {
                    state.position_saver.flush();
                }
            }
        });
}

/// Filters CLI arguments (skipping `args[0]`, the executable path) to existing
/// audio and playlist files that Luminous can open on cold start or via
/// single-instance handoff.
pub(crate) fn parse_open_file_args(args: &[String]) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|arg| {
            let path = std::path::Path::new(arg);
            path.is_file()
                && (luminous_metadata::playlist::PlaylistFormat::from_path(path).is_some()
                    || crate::collection::is_audio_file(path))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod startup_rendering_workaround_tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn test_webkitgtk_gpu_rendering_disabled_by_env() {
        use std::ffi::OsString;
        assert!(!webkitgtk_gpu_rendering_disabled_by(|_| None));
        assert!(webkitgtk_gpu_rendering_disabled_by(|key| {
            (key == "WEBKIT_DISABLE_DMABUF_RENDERER").then(|| OsString::from("1"))
        }));
        assert!(!webkitgtk_gpu_rendering_disabled_by(|_| Some(
            OsString::from("0")
        )));
    }

    #[test]
    fn test_webview2_occlusion_flag_added_to_empty_value() {
        assert_eq!(
            with_webview2_occlusion_disabled(""),
            "--disable-features=CalculateNativeWinOcclusion"
        );
    }

    #[test]
    fn test_webview2_occlusion_flag_appended_to_existing_args() {
        assert_eq!(
            with_webview2_occlusion_disabled("--some-other-flag"),
            "--some-other-flag --disable-features=CalculateNativeWinOcclusion"
        );
    }

    #[test]
    fn test_webview2_occlusion_flag_not_duplicated_if_already_present() {
        let already_set = "--disable-features=CalculateNativeWinOcclusion";
        assert_eq!(with_webview2_occlusion_disabled(already_set), already_set);

        let already_set_with_other = "--foo --disable-features=CalculateNativeWinOcclusion --bar";
        assert_eq!(
            with_webview2_occlusion_disabled(already_set_with_other),
            already_set_with_other
        );
    }

    #[test]
    fn test_webview2_occlusion_flag_merged_into_existing_disable_features() {
        assert_eq!(
            with_webview2_occlusion_disabled("--disable-features=msWebOOUI,msPdfOOUI"),
            "--disable-features=msWebOOUI,msPdfOOUI,CalculateNativeWinOcclusion"
        );

        assert_eq!(
            with_webview2_occlusion_disabled("--foo --disable-features=msWebOOUI --bar"),
            "--foo --disable-features=msWebOOUI,CalculateNativeWinOcclusion --bar"
        );
    }

    #[test]
    fn test_webview2_backgrounding_flags_added_to_empty_value() {
        assert_eq!(
            with_webview2_backgrounding_disabled(""),
            "--disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-background-timer-throttling"
        );
    }

    #[test]
    fn test_webview2_backgrounding_flags_appended_to_existing_args() {
        assert_eq!(
            with_webview2_backgrounding_disabled("--disable-features=CalculateNativeWinOcclusion"),
            "--disable-features=CalculateNativeWinOcclusion --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-background-timer-throttling"
        );
    }

    #[test]
    fn test_webview2_backgrounding_flags_not_duplicated_if_already_present() {
        let already_set = "--disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-background-timer-throttling";
        assert_eq!(
            with_webview2_backgrounding_disabled(already_set),
            already_set
        );
    }

    #[test]
    fn test_webview2_backgrounding_flags_only_add_missing_ones() {
        assert_eq!(
            with_webview2_backgrounding_disabled("--disable-renderer-backgrounding"),
            "--disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-background-timer-throttling"
        );
    }

    #[test]
    fn test_webview2_remote_debugging_flag_added_to_empty_value() {
        assert_eq!(
            with_webview2_remote_debugging("", 9222),
            "--remote-debugging-port=9222"
        );
    }

    #[test]
    fn test_webview2_remote_debugging_flag_appended_to_existing_args() {
        assert_eq!(
            with_webview2_remote_debugging("--disable-renderer-backgrounding", 9222),
            "--disable-renderer-backgrounding --remote-debugging-port=9222"
        );
    }

    #[test]
    fn test_webview2_remote_debugging_flag_not_duplicated_if_already_present() {
        let already_set = "--remote-debugging-port=9222";
        assert_eq!(
            with_webview2_remote_debugging(already_set, 9222),
            already_set
        );

        let already_set_with_other = "--foo --remote-debugging-port=9222 --bar";
        assert_eq!(
            with_webview2_remote_debugging(already_set_with_other, 9222),
            already_set_with_other
        );
    }

    #[test]
    fn test_webview2_remote_debugging_flag_with_custom_port() {
        assert_eq!(
            with_webview2_remote_debugging("", 9225),
            "--remote-debugging-port=9225"
        );
        assert_eq!(
            with_webview2_remote_debugging("--some-flag", 9225),
            "--some-flag --remote-debugging-port=9225"
        );
    }
}

#[cfg(test)]
mod open_file_args_tests {
    use super::parse_open_file_args;

    #[test]
    fn test_parse_open_file_args_filters_non_files_and_unsupported_extensions() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_open_file_args_")
            .tempdir()
            .unwrap();

        let exe = dir.path().join("luminous.exe");
        let audio = dir.path().join("track.flac");
        let playlist = dir.path().join("mix.m3u8");
        let text = dir.path().join("notes.txt");
        let subdir = dir.path().join("album_dir");
        std::fs::write(&exe, b"").unwrap();
        std::fs::write(&audio, b"").unwrap();
        std::fs::write(&playlist, b"").unwrap();
        std::fs::write(&text, b"").unwrap();
        std::fs::create_dir(&subdir).unwrap();

        let missing = dir.path().join("missing.mp3");

        let args = vec![
            exe.to_string_lossy().into_owned(),
            "--verbose".to_string(),
            subdir.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
            text.to_string_lossy().into_owned(),
            audio.to_string_lossy().into_owned(),
            playlist.to_string_lossy().into_owned(),
        ];

        assert_eq!(
            parse_open_file_args(&args),
            vec![
                audio.to_string_lossy().into_owned(),
                playlist.to_string_lossy().into_owned(),
            ]
        );
    }

    #[test]
    fn test_parse_open_file_args_empty_or_exe_only() {
        assert!(parse_open_file_args(&[]).is_empty());
        assert!(parse_open_file_args(&["luminous".to_string()]).is_empty());
    }
}

/// Installs `aws-lc-rs` as the process-wide default `rustls` `CryptoProvider`.
///
/// `tauri-plugin-updater` pulls in `rustls` with `ring` and installs `ring` as
/// the default provider whenever none is registered yet. Calling this at boot
/// before any plugins or `reqwest` clients are created ensures every outbound
/// TLS 1.3 connection (updater, metadata, scrobbling, remote streaming, add-on
/// store) advertises `X25519MLKEM768` hybrid post-quantum key exchange first.
fn ensure_pqc_tls_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }
}

#[cfg(test)]
mod user_agent_tests {
    /// Compared with `package.json`, not `CARGO_PKG_VERSION`: that one is only the
    /// app's version in this crate (#3105).
    #[test]
    fn user_agent_carries_the_app_version() {
        let package: serde_json::Value =
            serde_json::from_str(include_str!("../../package.json")).unwrap();
        let version = package["version"].as_str().unwrap();
        assert_eq!(
            super::APP_USER_AGENT,
            format!("LuminousMusicPlayer/{version}")
        );
    }
}

#[cfg(test)]
mod tls_provider_tests {
    #[test]
    fn test_pqc_tls_provider_advertises_x25519_mlkem768_first() {
        super::ensure_pqc_tls_provider();
        // Calling it a second time is a safe no-op.
        super::ensure_pqc_tls_provider();

        let provider = rustls::crypto::CryptoProvider::get_default()
            .expect("default rustls CryptoProvider should be installed");
        let first_kx = provider
            .kx_groups
            .first()
            .expect("provider must expose at least one key-exchange group");
        assert_eq!(first_kx.name(), rustls::NamedGroup::X25519MLKEM768);
    }
}

#[cfg(test)]
mod window_app_name_tests {
    use super::window_app_name_for;

    #[test]
    fn names_debug_sessions_and_test_flights() {
        assert_eq!(window_app_name_for(false, false), "Luminous");
        assert_eq!(window_app_name_for(false, true), "Luminous Test Flight");
        assert_eq!(window_app_name_for(true, false), "Luminous Debug");
        assert_eq!(window_app_name_for(true, true), "Luminous Debug");
    }
}

#[cfg(test)]
mod first_run_skipped_tests {
    use super::first_run_skipped_from;

    #[test]
    fn off_when_unset_empty_zero_or_false() {
        for value in [
            None,
            Some(""),
            Some("  "),
            Some("0"),
            Some("false"),
            Some("FALSE"),
        ] {
            assert!(!first_run_skipped_from(value), "{value:?}");
        }
    }

    #[test]
    fn on_for_any_other_value() {
        for value in [Some("1"), Some("true"), Some("yes")] {
            assert!(first_run_skipped_from(value), "{value:?}");
        }
    }
}
