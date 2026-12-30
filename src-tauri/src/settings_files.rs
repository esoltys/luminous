//! Shared settings as JSON files (#3407): `app.json`, `appearance.json` and
//! `views.json` in the data folder's `settings` folder.
//!
//! `app_state` stays the working copy. [`SettingsFiles::sync`] reads the files,
//! merges them three ways against what was last read or written, and brings the
//! database and the files into step. Where both sides changed a setting, the
//! file wins. It runs at launch, shortly after a setting changes (debounced via
//! [`notify_changed`]) and on exit; nothing watches the files. Hand-edited files
//! are picked up at launch, on exit, and whenever a setting is saved. Values go
//! straight into `app_state`, so a change read from a file records no OneDrive
//! sync op.
//!
//! What was last read or written is kept beside the files. It only counts while
//! the database carries [`SEEN_KEY`]: a new database takes the files' values,
//! and one restored from a backup, or changed by a version without this module,
//! writes its own over them.

use crate::hierarchy_sidecar::write_atomic;
use crate::ui_preferences::default_setting;
use anyhow::{Context, Result};
use parking_lot::{Condvar, Mutex};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

/// Folder inside the app data folder that holds the settings files.
pub const DIR_NAME: &str = "settings";
/// `app_state` marker: this database has been in step with the files.
pub const SEEN_KEY: &str = "settings_files_seen";
const BASE_FILE: &str = ".last-read.json";

/// What a setting's value looks like, in a file and in `app_state`.
#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Text,
    OneOf(&'static [&'static str]),
    /// Stored in `app_state` as JSON text, written to the file as real JSON.
    List,
    Object,
}

struct Setting {
    key: &'static str,
    kind: Kind,
    /// The default only the frontend knows; `ui_preferences` owns the rest.
    frontend_default: Option<&'static str>,
}

const fn setting(key: &'static str, kind: Kind) -> Setting {
    Setting {
        key,
        kind,
        frontend_default: None,
    }
}

const fn with_default(key: &'static str, kind: Kind, default: &'static str) -> Setting {
    Setting {
        key,
        kind,
        frontend_default: Some(default),
    }
}

impl Setting {
    fn default_text(&self) -> Option<String> {
        self.frontend_default
            .map(str::to_owned)
            .or_else(|| default_setting(self.key))
    }

    fn accepts(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Bool => value.is_boolean(),
            Kind::Text => value.is_string(),
            Kind::OneOf(allowed) => value.as_str().is_some_and(|v| allowed.contains(&v)),
            Kind::List => value.is_array(),
            Kind::Object => value.is_object(),
        }
    }

    /// The `app_state` text as a JSON value, `None` if it isn't one of this kind.
    fn decode(&self, text: &str) -> Option<Value> {
        let value = match self.kind {
            Kind::Bool => Value::Bool(text.parse().ok()?),
            Kind::Text | Kind::OneOf(_) => Value::String(text.to_owned()),
            Kind::List | Kind::Object => serde_json::from_str(text).ok()?,
        };
        self.accepts(&value).then_some(value)
    }

    fn encode(value: &Value) -> String {
        match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    /// `value` if it is a valid choice other than the default. Absent, invalid
    /// and default values all come out as `None`.
    fn chosen(&self, value: Option<&Value>) -> Option<Value> {
        let value = value.filter(|v| self.accepts(v))?;
        let default = self.default_text().and_then(|d| self.decode(&d));
        (default.as_ref() != Some(value)).then(|| value.clone())
    }
}

const VIEW: Kind = Kind::OneOf(&["cards", "compact", "rows"]);

const APP: &[Setting] = &[
    setting("language", Kind::Text),
    setting(
        "week_start_choice",
        Kind::OneOf(&["default", "sunday", "monday", "saturday"]),
    ),
    setting(
        "date_format",
        Kind::OneOf(&["default", "iso", "dmy", "mdy"]),
    ),
    setting("time_format", Kind::OneOf(&["default", "12", "24"])),
    with_default("context_enrichment_enabled", Kind::Bool, "true"),
    setting("discover_enabled", Kind::Bool),
    setting("fanart_fetch_photo", Kind::Bool),
    setting("fanart_fetch_logo", Kind::Bool),
    setting("fanart_fetch_background", Kind::Bool),
    setting("fanart_fetch_album_cover", Kind::Bool),
    setting("fanart_fetch_disc_art", Kind::Bool),
    setting("auto_playlists_genre", Kind::Bool),
    setting("auto_playlists_decade", Kind::Bool),
    setting("auto_playlists_artist_tag", Kind::Bool),
    setting("auto_playlists_bpm", Kind::Bool),
    setting("auto_playlists_language", Kind::Bool),
    setting("auto_playlists_country", Kind::Bool),
    setting("auto_playlists_daypart", Kind::Bool),
    with_default("picard_missing_playlist_enabled", Kind::Bool, "false"),
    with_default("welcome_seen", Kind::Bool, "false"),
    with_default("walkthrough_completed", Kind::Bool, "false"),
    with_default("walkthrough_seen_steps", Kind::Text, ""),
];

const APPEARANCE: &[Setting] = &[
    with_default("active_theme_id", Kind::Text, "system"),
    with_default(
        "color_scheme_mode",
        Kind::OneOf(&["light", "dark", "system"]),
        "system",
    ),
    with_default("active_overlay_addon_id", Kind::Text, ""),
    setting("rating_style", Kind::OneOf(&["heart", "stars", "both"])),
    setting("seekbar_mode", Kind::OneOf(&["waveform", "bands"])),
    setting("visualizer_preset", Kind::Text),
    with_default("shader_preset_pinned", Kind::List, "[]"),
];

const VIEWS: &[Setting] = &[
    setting("albums_view_mode", VIEW),
    setting("artists_view_mode", VIEW),
    setting("playlists_auto_view_mode", VIEW),
    setting("playlists_custom_view_mode", VIEW),
    setting("genre_view_mode", Kind::OneOf(&["genre", "tags"])),
    setting("genre_cards_view_mode", VIEW),
    setting("pinned_view_mode", VIEW),
    setting("mixes_view_mode", VIEW),
    setting("radio_saved_view_mode", VIEW),
    setting("radio_station_lists_view_mode", VIEW),
    setting("artist_releases_view_mode", VIEW),
    setting("artist_playlists_view_mode", VIEW),
    with_default("home_discover_view", VIEW, "compact"),
    setting("genre_sort_field", Kind::OneOf(&["name", "count"])),
    setting("genre_sort_asc", Kind::Bool),
    with_default("sort_song_field", Kind::Text, "title"),
    with_default("sort_song_asc", Kind::Bool, "true"),
    setting("sort_album_field", Kind::Text),
    with_default("sort_album_asc", Kind::Bool, "true"),
    setting("sort_artist_field", Kind::Text),
    with_default("sort_artist_asc", Kind::Bool, "true"),
    setting("sort_auto_playlist_field", Kind::Text),
    setting("sort_auto_playlist_asc", Kind::Bool),
    setting("sort_custom_playlist_field", Kind::Text),
    setting("sort_custom_playlist_asc", Kind::Bool),
    with_default("luminous_visible_columns", Kind::Object, "{}"),
    with_default("luminous_column_widths", Kind::Object, "{}"),
    with_default("luminous_recent_searches", Kind::List, "[]"),
    with_default("navigation_collapsedSections", Kind::List, "[]"),
    with_default("layout_sidebarOpen", Kind::Bool, "true"),
    with_default("layout_rightPanelPinned", Kind::Bool, "true"),
    with_default("miniplayer_show_lyrics", Kind::Bool, "false"),
    setting("stats_range", Kind::Text),
];

const FILES: [(&str, &[Setting]); 3] = [
    ("app.json", APP),
    ("appearance.json", APPEARANCE),
    ("views.json", VIEWS),
];

/// A file that couldn't be read. It is left as it is, and the settings keep
/// the values last read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Problem {
    pub path: String,
    /// 1-based line of the fault, 0 when the file couldn't be opened at all.
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Outcome {
    /// Settings a file changed in the database.
    pub changed: Vec<&'static str>,
    /// Problems the pass before didn't have.
    pub new_problems: Vec<Problem>,
}

#[derive(Default)]
struct State {
    problems: Vec<Problem>,
    /// Invalid values already logged, so a slow re-read doesn't repeat them.
    warned: HashSet<String>,
}

#[derive(Default)]
struct SaverState {
    dirty: bool,
    stop: bool,
    handle: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct SaverControl {
    state: Mutex<SaverState>,
    wake: Condvar,
}

impl SaverControl {
    fn notify(&self) {
        let mut state = self.state.lock();
        state.dirty = true;
        self.wake.notify_one();
    }

    fn stop(&self) {
        let handle = {
            let mut state = self.state.lock();
            state.stop = true;
            self.wake.notify_one();
            state.handle.take()
        };
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

pub struct SettingsFiles {
    dir: PathBuf,
    state: Mutex<State>,
    saver: Arc<SaverControl>,
}

impl SettingsFiles {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            dir: app_data_dir.join(DIR_NAME),
            state: Mutex::new(State::default()),
            saver: Arc::new(SaverControl::default()),
        }
    }

    /// The files that couldn't be read on the last pass.
    pub fn problems(&self) -> Vec<Problem> {
        self.state.lock().problems.clone()
    }

    /// [`Self::sync`], but only if a setting changed in the database since the
    /// files were last read or written.
    pub fn sync_if_changed(&self, conn: &Connection) -> Result<Outcome> {
        let base = self.read_base(conn)?;
        let changed_in_db = match &base {
            None => true,
            Some(base) => {
                let mut changed = false;
                'files: for (name, settings) in FILES {
                    let file = base.get(name).and_then(Value::as_object);
                    for s in settings {
                        let db = s.chosen(read(conn, s.key)?.and_then(|v| s.decode(&v)).as_ref());
                        if db != s.chosen(file.and_then(|f| f.get(s.key))) {
                            changed = true;
                            break 'files;
                        }
                    }
                }
                changed
            }
        };
        if changed_in_db {
            self.sync(conn)
        } else {
            Ok(Outcome::default())
        }
    }

    /// Brings the files and the database into step.
    pub fn sync(&self, conn: &Connection) -> Result<Outcome> {
        let mut state = self.state.lock();
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("creating {}", self.dir.display()))?;
        let old_base = self.read_base(conn)?;
        let mut base = old_base.clone().unwrap_or_default();
        let mut outcome = Outcome::default();
        let mut problems = Vec::new();

        for (name, settings) in FILES {
            let path = self.dir.join(name);
            let file = match read_object(&path) {
                Ok(file) => file,
                Err(problem) => {
                    problems.push(problem);
                    continue;
                }
            };
            let last = old_base
                .as_ref()
                .and_then(|b| b.get(name))
                .and_then(Value::as_object);
            let mut out = file.clone().unwrap_or_default();

            for s in settings {
                let stored = read(conn, s.key)?;
                let db = s.chosen(stored.as_deref().and_then(|v| s.decode(v)).as_ref());
                let raw = file.as_ref().and_then(|f| f.get(s.key));
                let file_wins = match (&file, last) {
                    // No file (first run, or deleted): write it from the database.
                    (None, _) => false,
                    // No record of the file: it wins wherever it says something.
                    (Some(_), None) => raw.is_some(),
                    (Some(_), Some(last)) => raw != last.get(s.key),
                };
                if file_wins {
                    if let Some(value) = raw.filter(|v| !s.accepts(v)) {
                        let warning = format!("{name}: '{}' can't be {value}", s.key);
                        if state.warned.insert(warning.clone()) {
                            log::warn!("{warning}; using the default");
                        }
                    }
                    let wanted = s.chosen(raw);
                    if wanted != db {
                        // The default is stored where known, so open windows
                        // reload it instead of keeping the old value.
                        match wanted
                            .as_ref()
                            .map(Setting::encode)
                            .or_else(|| s.default_text())
                        {
                            Some(text) => write(conn, s.key, &text)?,
                            None => delete(conn, s.key)?,
                        }
                        outcome.changed.push(s.key);
                    }
                } else if file.is_none() || db != s.chosen(last.and_then(|l| l.get(s.key))) {
                    match db {
                        Some(value) => out.insert(s.key.to_owned(), value),
                        None => out.remove(s.key),
                    };
                }
            }

            if file.as_ref() != Some(&out) {
                let mut text = serde_json::to_string_pretty(&out)?;
                text.push('\n');
                if let Err(e) = write_atomic(&path, &text) {
                    problems.push(Problem {
                        path: path.display().to_string(),
                        line: 0,
                        message: format!("{e:#}"),
                    });
                    continue;
                }
            }
            base.insert(name.to_owned(), Value::Object(out));
        }

        if old_base.as_ref() != Some(&base) {
            write_atomic(&self.dir.join(BASE_FILE), &serde_json::to_string(&base)?)?;
        }
        if read(conn, SEEN_KEY)?.is_none() {
            write(conn, SEEN_KEY, "1")?;
        }

        for problem in problems.iter().filter(|p| !state.problems.contains(p)) {
            log::error!(
                "Couldn't use settings file {} (line {}): {}",
                problem.path,
                problem.line,
                problem.message
            );
            outcome.new_problems.push(problem.clone());
        }
        state.problems = problems;
        Ok(outcome)
    }

    /// What was last read or written, if this database was there for it.
    fn read_base(&self, conn: &Connection) -> Result<Option<Map<String, Value>>> {
        if read(conn, SEEN_KEY)?.is_none() {
            return Ok(None);
        }
        Ok(read_object(&self.dir.join(BASE_FILE)).ok().flatten())
    }
}

/// Maximum delay after a setting changes before writing the files.
const SAVE_INTERVAL: Duration = Duration::from_secs(2);

fn run_saver_loop(control: &SaverControl, debounce: Duration, mut on_save: impl FnMut()) {
    let mut state = control.state.lock();
    loop {
        while !state.dirty && !state.stop {
            control.wake.wait(&mut state);
        }
        if state.stop {
            return;
        }
        // Coalesce bursty writes over a fixed window from the first change so
        // continuous updates can't defer saving indefinitely.
        let deadline = Instant::now() + debounce;
        while !state.stop && !control.wake.wait_until(&mut state, deadline).timed_out() {}
        if state.stop {
            return;
        }
        state.dirty = false;
        drop(state);
        on_save();
        state = control.state.lock();
    }
}

/// Wakes the background saver after a setting write. No-op when settings files
/// aren't managed (for example, on a read-only database or in unit tests).
///
/// New IPC commands that write a tracked setting via
/// `sync::persist_and_record_setting` should call this, since that function
/// only has a database connection.
pub(crate) fn notify_changed(app: &tauri::AppHandle) {
    if let Some(files) = app.try_state::<Arc<SettingsFiles>>() {
        files.saver.notify();
    }
}

/// Starts the debounced background saver thread. It sleeps until
/// [`notify_changed`] marks a setting dirty or [`save_on_exit`] stops it.
/// Hand-edited files are read on the way, and open windows are told what they
/// changed.
pub(crate) fn spawn_saver(app: tauri::AppHandle, db: Arc<crate::db::Database>) {
    let Some(files) = app.try_state::<Arc<SettingsFiles>>() else {
        return;
    };
    let saver = Arc::clone(&files.saver);
    let thread_saver = Arc::clone(&saver);
    let spawned = std::thread::Builder::new()
        .name("luminous-settings-saver".into())
        .spawn(move || {
            run_saver_loop(&thread_saver, SAVE_INTERVAL, || {
                let Some(files) = app.try_state::<Arc<SettingsFiles>>() else {
                    return;
                };
                match save(&files, &db) {
                    Ok(outcome) => announce(&app, &db, outcome),
                    Err(e) => log::warn!("Couldn't save the settings files: {e:#}"),
                }
            });
        });
    match spawned {
        Ok(handle) => {
            let mut state = saver.state.lock();
            if state.stop {
                drop(state);
                let _ = handle.join();
            } else {
                state.handle = Some(handle);
            }
        }
        Err(e) => log::warn!("Couldn't start the settings saver thread: {e}"),
    }
}

pub(crate) fn save_on_exit(app: &tauri::AppHandle) {
    let Some(files) = app.try_state::<Arc<SettingsFiles>>() else {
        return;
    };
    files.saver.stop();
    let Some(state) = app.try_state::<crate::AppState>() else {
        return;
    };
    if let Err(e) = save(&files, &state.db) {
        log::warn!("Couldn't save the settings files on exit: {e:#}");
    }
}

fn save(files: &SettingsFiles, db: &crate::db::Database) -> Result<Outcome> {
    let conn = db.pool.get()?;
    files.sync_if_changed(&conn)
}

fn announce(app: &tauri::AppHandle, db: &crate::db::Database, outcome: Outcome) {
    if !outcome.new_problems.is_empty() {
        let _ = app.emit("settings-file-problems", &outcome.new_problems);
    }
    if outcome.changed.is_empty() {
        return;
    }
    let _ = app.emit("settings-changed", ());
    let _ = app.emit("themes-changed", ());
    if outcome
        .changed
        .contains(&crate::commands::context::ONLINE_ENABLED_KEY)
    {
        let enabled = db
            .pool
            .get()
            .is_ok_and(|conn| crate::network_policy::is_online_enabled(&conn));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<crate::AppState>();
            crate::commands::context::apply_online_mode(enabled, &state, &app).await;
        });
    }
}

/// The JSON object in `path`, `None` if there is no file.
fn read_object(path: &Path) -> Result<Option<Map<String, Value>>, Problem> {
    let problem = |line: usize, message: String| Problem {
        path: path.display().to_string(),
        line,
        message,
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(problem(0, e.to_string())),
    };
    // Some editors save with a byte order mark.
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map(Some)
        .map_err(|e| problem(e.line(), e.to_string()))
}

fn read(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = ?1",
        params![key],
        |row| row.get(0),
    )
    .optional()
}

fn write(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

fn delete(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM app_state WHERE key = ?1", params![key])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::settings_allowlist::SYNCABLE_SETTING_KEYS;
    use serde_json::json;

    struct Fixture {
        dir: tempfile::TempDir,
        conn: Connection,
        files: SettingsFiles,
    }

    fn database() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT)")
            .unwrap();
        conn
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let files = SettingsFiles::new(dir.path());
            Self {
                dir,
                conn: database(),
                files,
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(DIR_NAME).join(name)
        }

        fn file(&self, name: &str) -> Value {
            serde_json::from_str(&std::fs::read_to_string(self.path(name)).unwrap()).unwrap()
        }

        fn edit(&self, name: &str, value: Value) {
            std::fs::write(self.path(name), value.to_string()).unwrap();
        }

        fn set(&self, key: &str, value: &str) {
            write(&self.conn, key, value).unwrap();
        }

        fn get(&self, key: &str) -> Option<String> {
            read(&self.conn, key).unwrap()
        }

        fn sync(&self) -> Outcome {
            self.files.sync(&self.conn).unwrap()
        }
    }

    #[test]
    fn first_run_writes_only_changed_settings_and_keeps_the_database() {
        let f = Fixture::new();
        f.set("rating_style", "stars");
        f.set("seekbar_mode", "waveform");
        f.set("auto_playlists_bpm", "false");
        f.set("luminous_column_widths", r#"{"title":200}"#);
        f.set("fanart_api_key", "secret");

        assert!(f.sync().changed.is_empty());

        assert_eq!(f.file("appearance.json"), json!({"rating_style": "stars"}));
        assert_eq!(f.file("app.json"), json!({"auto_playlists_bpm": false}));
        assert_eq!(
            f.file("views.json"),
            json!({"luminous_column_widths": {"title": 200}})
        );
        assert_eq!(f.get("seekbar_mode").as_deref(), Some("waveform"));
        assert_eq!(f.get("fanart_api_key").as_deref(), Some("secret"));
    }

    #[test]
    fn each_side_keeps_its_own_change_and_the_file_wins_a_clash() {
        let f = Fixture::new();
        f.sync();
        f.edit(
            "appearance.json",
            json!({"rating_style": "stars", "seekbar_mode": "bands", "mine": 1}),
        );
        f.set("rating_style", "both");
        f.set("color_scheme_mode", "dark");

        let outcome = f.sync();

        assert_eq!(outcome.changed, ["rating_style", "seekbar_mode"]);
        assert_eq!(f.get("rating_style").as_deref(), Some("stars"));
        assert_eq!(f.get("seekbar_mode").as_deref(), Some("bands"));
        assert_eq!(
            f.file("appearance.json"),
            json!({
                "rating_style": "stars",
                "seekbar_mode": "bands",
                "color_scheme_mode": "dark",
                "mine": 1
            })
        );
    }

    #[test]
    fn going_back_to_the_default_works_from_either_side() {
        let f = Fixture::new();
        f.set("rating_style", "stars");
        f.set("seekbar_mode", "bands");
        f.sync();

        f.set("rating_style", "heart");
        f.files.sync_if_changed(&f.conn).unwrap();
        assert_eq!(f.file("appearance.json"), json!({"seekbar_mode": "bands"}));

        f.edit("appearance.json", json!({}));
        f.sync();
        assert_eq!(f.get("seekbar_mode").as_deref(), Some("waveform"));
    }

    #[test]
    fn an_invalid_value_reads_as_the_default_and_stays_in_the_file() {
        let f = Fixture::new();
        f.set("rating_style", "stars");
        f.sync();
        f.edit("appearance.json", json!({"rating_style": "hearts"}));

        f.sync();
        assert_eq!(f.get("rating_style").as_deref(), Some("heart"));
        assert_eq!(f.file("appearance.json"), json!({"rating_style": "hearts"}));
    }

    #[test]
    fn a_damaged_file_is_reported_once_and_never_overwritten() {
        let f = Fixture::new();
        f.set("rating_style", "stars");
        f.sync();
        let damaged = "{\n  \"rating_style\": \"both\",\n  oops\n}";
        std::fs::write(f.path("appearance.json"), damaged).unwrap();
        f.set("seekbar_mode", "bands");

        let outcome = f.sync();
        assert_eq!(outcome.new_problems.len(), 1);
        assert_eq!(outcome.new_problems[0].line, 3);
        assert_eq!(f.get("rating_style").as_deref(), Some("stars"));
        assert!(f.sync().new_problems.is_empty());
        assert_eq!(
            std::fs::read_to_string(f.path("appearance.json")).unwrap(),
            damaged
        );

        // Once it parses again, both sides' changes come through.
        f.edit("appearance.json", json!({"rating_style": "both"}));
        f.sync();
        assert!(f.files.problems().is_empty());
        assert_eq!(f.get("rating_style").as_deref(), Some("both"));
        assert_eq!(f.file("appearance.json")["seekbar_mode"], "bands");
    }

    #[test]
    fn a_new_database_takes_the_files_and_an_older_one_overwrites_them() {
        let mut f = Fixture::new();
        f.set("rating_style", "stars");
        f.sync();

        f.conn = database();
        f.sync();
        assert_eq!(f.get("rating_style").as_deref(), Some("stars"));

        // Restored from a backup, or changed by a version without the files.
        f.set("rating_style", "both");
        f.sync();
        assert_eq!(f.file("appearance.json"), json!({"rating_style": "both"}));
    }

    #[test]
    fn a_deleted_file_is_written_again_from_the_database() {
        let f = Fixture::new();
        f.set("rating_style", "stars");
        f.sync();
        std::fs::remove_file(f.path("appearance.json")).unwrap();

        f.sync();
        assert_eq!(f.get("rating_style").as_deref(), Some("stars"));
        assert_eq!(f.file("appearance.json"), json!({"rating_style": "stars"}));
    }

    #[test]
    fn a_change_read_from_a_file_records_no_sync_op() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        crate::sync::set_onedrive_sync_enabled(&conn, true).unwrap();
        let files = SettingsFiles::new(dir.path());
        files.sync(&conn).unwrap();
        let queued = crate::sync::pending_ops(&conn, 100).unwrap().len();

        std::fs::write(
            dir.path().join(DIR_NAME).join("appearance.json"),
            r#"{"rating_style":"stars"}"#,
        )
        .unwrap();
        assert_eq!(files.sync(&conn).unwrap().changed, ["rating_style"]);
        assert_eq!(crate::sync::pending_ops(&conn, 100).unwrap().len(), queued);
    }

    /// A new syncable setting has to be given a file, or a reason not to.
    #[test]
    fn every_syncable_setting_has_a_file_or_is_left_out_on_purpose() {
        const LEFT_OUT: &[&str] = &[
            // Fades: a later step.
            "fade_pause_enabled",
            "fade_pause_duration_ms",
            "crossfade_auto_mode",
            "crossfade_auto_enabled",
            "crossfade_auto_duration_secs",
            "crossfade_suppress_same_album",
            // Where you are, not how you like it.
            "layout_sidebarWidth",
            "layout_lastExpandedSidebarWidth",
            "layout_rightPanelWidth",
            "layout_immersiveMode",
            "layout_immersiveView",
            "layout_isMiniplayer",
            // A marker for reading `language`, not a setting.
            "language_tags",
        ];
        let filed: Vec<&str> = FILES
            .iter()
            .flat_map(|(_, settings)| settings.iter().map(|s| s.key))
            .collect();
        for key in SYNCABLE_SETTING_KEYS {
            assert_ne!(filed.contains(key), LEFT_OUT.contains(key), "{key}");
        }
        for key in filed {
            assert!(SYNCABLE_SETTING_KEYS.contains(&key), "{key}");
        }
    }

    #[test]
    fn saver_sleeps_when_idle_coalesces_bursts_and_stops_cleanly() {
        let saver = Arc::new(SaverControl::default());
        let (saved_tx, saved_rx) = std::sync::mpsc::channel();
        let thread_saver = Arc::clone(&saver);
        let handle = std::thread::spawn(move || {
            run_saver_loop(&thread_saver, Duration::from_millis(60), || {
                let _ = saved_tx.send(());
            });
        });
        saver.state.lock().handle = Some(handle);

        // Idle: no save fires without a notification.
        assert!(saved_rx.recv_timeout(Duration::from_millis(120)).is_err());

        // Bursty notifications coalesce into a single save after debounce.
        saver.notify();
        std::thread::sleep(Duration::from_millis(20));
        saver.notify();
        std::thread::sleep(Duration::from_millis(20));
        saver.notify();

        saved_rx.recv_timeout(Duration::from_millis(500)).unwrap();
        assert!(saved_rx.recv_timeout(Duration::from_millis(120)).is_err());

        // Stop exits promptly even while a debounced save is pending.
        let started = Instant::now();
        saver.notify();
        saver.stop();
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(saved_rx.try_recv().is_err());
    }
}
