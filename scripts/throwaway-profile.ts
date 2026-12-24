#!/usr/bin/env bun
/**
 * Shared throwaway-profile launcher for app scripts (benchmarks, screenshots,
 * tutorials, and motion graphics).
 *
 * Runs the real Luminous executable inside an isolated temporary directory pair
 * (`LUMINOUS_DATA_DIR` and `WEBVIEW2_USER_DATA_FOLDER`) with WebView2's Chrome
 * DevTools Protocol (CDP) port open (port 9222).
 *
 * This ensures:
 * 1. The test or benchmark instance never reads or writes the user's real database.
 * 2. `localStorage` and browser caches start clean.
 * 3. The process can be driven or inspected over CDP without touching the user's live app.
 * 4. The profile can be cleanly disposed of (or preserved with `keepProfiles`).
 * 5. The first-launch screens (welcome, tour, what's new) stay hidden through
 *    `LUMINOUS_SKIP_FIRST_RUN`, without marking them seen in the profile
 *    (pass `firstRun: true` to see them).
 */

import { Database } from "bun:sqlite";
import { execFileSync, spawn } from "node:child_process";
import {
  closeSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { CdpClient } from "./monitor-cdp";
import { DevtoolsDriver } from "./devtools-driver";

export { DevtoolsDriver } from "./devtools-driver";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TAURI_CONF_PATH = path.join(REPO_ROOT, "src-tauri", "tauri.conf.json");
const TAURI_WINDOWS_CONF_PATH = path.join(REPO_ROOT, "src-tauri", "tauri.windows.conf.json");

/**
 * Resolves the location of the live Luminous SQLite database:
 * `{appDataDir}/luminous.db`.
 */
export function defaultDbPath(): string | undefined {
  let identifier: string;
  try {
    identifier = JSON.parse(readFileSync(TAURI_CONF_PATH, "utf8")).identifier;
  } catch {
    return undefined;
  }
  if (process.platform === "win32" && existsSync(TAURI_WINDOWS_CONF_PATH)) {
    try {
      const windowsIdentifier = JSON.parse(
        readFileSync(TAURI_WINDOWS_CONF_PATH, "utf8"),
      ).identifier;
      if (windowsIdentifier) identifier = windowsIdentifier;
    } catch {
      // Fall back to the base identifier if the override file is malformed.
    }
  }
  if (!identifier) return undefined;

  const home = homedir();
  let appDataDir: string;
  switch (process.platform) {
    case "win32":
      appDataDir = path.join(
        process.env.APPDATA ?? path.join(home, "AppData", "Roaming"),
        identifier,
      );
      break;
    case "darwin":
      appDataDir = path.join(home, "Library", "Application Support", identifier);
      break;
    default:
      appDataDir = path.join(
        process.env.XDG_DATA_HOME ?? path.join(home, ".local", "share"),
        identifier,
      );
  }
  return path.join(appDataDir, "luminous.db");
}
export const CDP_PORT = 9222;

export const TRACK_COLUMNS =
  "id, title, album, filetype, samplerate, bitdepth, bitrate, length_nanosec";

/**
 * The environment that hides the first-launch screens (welcome modal, tour, what's-new modal)
 * for one run. They would otherwise cover the measured or captured view. The app hides them
 * without recording them as seen, so the profile stays a genuinely fresh one.
 */
export function skipFirstRunEnv(showFirstRun: boolean): Record<string, string> {
  return showFirstRun ? {} : { LUMINOUS_SKIP_FIRST_RUN: "1" };
}

/**
 * An empty value records "no default library" as a deliberate choice, so the
 * app never links a watched folder and writes its genre hierarchy sidecar
 * into a music folder (hierarchy_sidecar::ensure_default).
 */
export const NO_DEFAULT_LIBRARY = { default_library_path: "" };

/**
 * The fixed view measured launches and scene scripts open to:
 * Collection → Songs (or Albums), with nothing selected.
 */
export const canonicalView = (subTab: "songs" | "albums") => ({
  active_tab: "collection",
  active_sub_tab: subTab,
});

/**
 * Sensible baseline app_state for throwaway profiles:
 * - Disables default library auto-linking (prevents hierarchy sidecars in music folders).
 * - Opens to Collection → Songs view with nothing selected.
 */
export const DEFAULT_APP_STATE: Record<string, string> = {
  ...NO_DEFAULT_LIBRARY,
  ...canonicalView("songs"),
};

export interface SongRecord {
  id: number;
  title: string;
  album: string;
  filetype: number;
  samplerate: number;
  bitdepth: number | null;
  bitrate: number;
  length_nanosec: number;
}

export interface WindowDimensions {
  width: number;
  height: number;
}

export interface ProfileOptions {
  /** Path to the Luminous executable. Defaults to {@link defaultReleaseExe}. */
  exe?: string;
  /** Remote debugging port for CDP. Defaults to 9222. */
  port?: number;
  /** Pinned outer window size in physical pixels. */
  window?: WindowDimensions;
  /** Library folders to add and scan upon start. */
  libraryFolders?: string[];
  /** App state keys to pre-seed into SQLite before the first launch. Overrides DEFAULT_APP_STATE. */
  appState?: Record<string, string | null>;
  /**
   * Show the first-launch screens (welcome modal, tour, what's-new modal). Defaults to false:
   * the launch sets `LUMINOUS_SKIP_FIRST_RUN`, so a fresh profile starts in the main window.
   * Set it to check those screens themselves.
   */
  firstRun?: boolean;
  /** If true, keeps temporary profile folders on disk after disposal. */
  keepProfiles?: boolean;
  /**
   * Path to a real luminous.db to start from. The profile gets a private copy (stats,
   * pins, playlists, library), so anything the run does lands in the copy and is
   * discarded; the original is only read. See {@link cloneDatabase}.
   */
  cloneFrom?: string;
}

export interface LaunchOptions {
  /** Window dimensions override for this launch. Defaults to ProfileOptions.window. */
  window?: WindowDimensions;
  /** Maximum seconds to wait for CDP readiness. Defaults to 60. */
  timeoutSec?: number;
}

const sleep = (sec: number) => new Promise((r) => setTimeout(r, sec * 1000));

// ── Win32 window helpers (via PowerShell) ─────────────────────────────────

const PIN_WINDOW = `
Add-Type -Namespace LumPerf -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f);
'@
$main = Get-Process -Name LuminousMusicPlayer -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $main) { throw 'Luminous main window not found' }
[LumPerf.Win]::ShowWindow($main.MainWindowHandle, 9) | Out-Null
`;

function ps(script: string): string {
  if (process.platform !== "win32") return "";
  return execFileSync("powershell", ["-NoProfile", "-Command", script], {
    encoding: "utf8",
  }).trim();
}

/**
 * Keys in the clone that would reach outside the machine: scrobbling to Last.fm /
 * ListenBrainz (a played song would otherwise scrobble for real) and Discord presence.
 */
const OUTWARD_KEY_PATTERNS = ["scrobbler_%", "listenbrainz_%", "discord_%"];

/**
 * Copies `source` to `dest` with VACUUM INTO (consistent even while the app has it open
 * in WAL mode; the source is opened read-only) and makes the copy safe to run. The copy
 * still points at the real library files, so anything that would write to them or reach
 * outside the machine is switched off:
 * - scrobbling, ListenBrainz and Discord presence (OUTWARD_KEY_PATTERNS) and any queued Subsonic scrobbles;
 * - auto-organize, which moves files on disk when the watcher sees a change;
 * - songs that are dev fixtures (under tests/fixtures, or served from a loopback test server) are
 *   dropped from the copy, so docs shots never show them;
 * - a library with no chosen default is pinned to "none" so the app can't link one and
 *   write a hierarchy sidecar into a music folder.
 * Left as is: WebDAV/Subsonic servers (background sync only writes to the copy).
 */
export function cloneDatabase(source: string, dest: string): void {
  if (!existsSync(source)) throw new Error(`No database to clone at ${source}.`);
  const src = new Database(source, { readonly: true });
  try {
    src.exec("PRAGMA busy_timeout = 5000");
    src.run("VACUUM INTO ?", [dest]);
  } finally {
    src.close();
  }
  const copy = new Database(dest);
  try {
    for (const pattern of OUTWARD_KEY_PATTERNS)
      copy.run("DELETE FROM app_state WHERE key LIKE ?", [pattern]);
    const hasTable = (name: string) =>
      !!copy.query("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?").get(name);
    if (hasTable("songs")) {
      copy.run("PRAGMA foreign_keys = ON"); // so dependent rows (stats, playlist entries) go with the songs
      copy.run(
        "DELETE FROM songs WHERE path LIKE '%tests%fixtures%' OR path LIKE 'http://127.0.0.1:%' OR path LIKE 'http://localhost:%'",
      );
    }
    if (hasTable("subsonic_scrobble_queue")) copy.run("DELETE FROM subsonic_scrobble_queue");
    const organize = copy
      .query("SELECT value FROM app_state WHERE key = 'organize_config'")
      .get() as { value: string } | null;
    if (organize) {
      const config = JSON.parse(organize.value) as Record<string, unknown>;
      config.auto_organize = false;
      copy.run("UPDATE app_state SET value = ? WHERE key = 'organize_config'", [
        JSON.stringify(config),
      ]);
    }
    const hasDefault = copy
      .query("SELECT 1 FROM app_state WHERE key = 'default_library_path'")
      .get();
    if (!hasDefault)
      copy.run("INSERT INTO app_state (key, value) VALUES ('default_library_path', '')");
  } finally {
    copy.close();
  }
}

/** Pins the app's main window to position (100, 100) with the given dimensions. */
export function pinWindow(w: number, h: number): void {
  if (process.platform !== "win32") return;
  ps(
    `${PIN_WINDOW}[LumPerf.Win]::SetWindowPos($main.MainWindowHandle, [IntPtr]::Zero, 100, 100, ${w}, ${h}, 0x14) | Out-Null`,
  );
}

/** Checks whether a Luminous process is currently running on the system. */
export function isRunning(): boolean {
  if (process.platform !== "win32") return false;
  return ps("@(Get-Process -Name LuminousMusicPlayer -ErrorAction SilentlyContinue).Count") !== "0";
}

/** Force-kills any running LuminousMusicPlayer processes. */
export function killProcess(): void {
  if (process.platform !== "win32") return;
  ps("Get-Process -Name LuminousMusicPlayer -ErrorAction SilentlyContinue | Stop-Process -Force");
}

/** How many WebView2 processes are still running against `userDataDir` (they outlive the main exe for a moment). */
function webviewProcessCount(userDataDir: string): number {
  const escaped = userDataDir.replace(/'/g, "''");
  return Number(
    ps(
      `@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like '*${escaped}*' }).Count`,
    ),
  );
}

/** Closes via WM_CLOSE (not a kill) so the app saves its state on the way out. */
export async function closeGracefully(timeoutSec = 30): Promise<void> {
  if (process.platform !== "win32") return;
  if (!isRunning()) return;
  ps(
    "Get-Process -Name LuminousMusicPlayer -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null }",
  );
  for (let i = 0; i < timeoutSec; i++) {
    if (!isRunning()) return;
    await sleep(1);
  }
  throw new Error(
    `Luminous didn't exit within ${timeoutSec}s of being asked to close; close it by hand.`,
  );
}

/**
 * Builds older than #1197 save window placement in the real profile's config
 * folder even under LUMINOUS_DATA_DIR (newer ones keep it in the scratch
 * profile), so the real file is snapshotted up front and put back after.
 * Returns the restore function.
 */
export function protectRealWindowState(): () => void {
  const dbPath = defaultDbPath();
  const file = path.join(path.dirname(dbPath ?? ""), ".window-state.json");
  const saved = existsSync(file) ? readFileSync(file) : null;
  return () => {
    if (saved) writeFileSync(file, saved);
    else rmSync(file, { force: true });
  };
}

/**
 * The release exe Cargo builds for `repoRoot`. Asks Cargo for its target dir rather than assuming
 * `<repoRoot>/target`, because a local `.cargo/config.toml` `build.target-dir` or `CARGO_TARGET_DIR`
 * can point every worktree at one shared dir. Falls back to `<repoRoot>/target` if cargo isn't on PATH.
 */
export function defaultReleaseExe(repoRoot: string = REPO_ROOT): string {
  let targetDir = path.join(repoRoot, "target");
  try {
    const metadata = execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
      cwd: repoRoot,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    });
    targetDir = JSON.parse(metadata).target_directory;
  } catch {
    // keep the conventional location
  }
  return path.join(targetDir, "release", "LuminousMusicPlayer.exe");
}

/** Validates that environment preconditions for driving Luminous are met. */
export function checkPreconditions(exe: string): void {
  if (process.platform !== "win32") {
    throw new Error(
      "This runner is Windows-only (it needs WebView2's CDP port). See docs/performance/README.md for Linux steps.",
    );
  }
  if (isRunning()) {
    throw new Error(
      "Luminous is already running. Close it first — launching a second instance would hand off to yours.",
    );
  }
  if (!existsSync(exe)) {
    throw new Error(
      `The release build wasn't found at ${exe}. Build it first: bun run tauri build --no-bundle (or pass --exe).`,
    );
  }
}

// ── Throwaway AppProfile ──────────────────────────────────────────────────

/**
 * An isolated throwaway Luminous environment with dedicated temp AppData
 * and WebView2 user data directories.
 */
export class AppProfile {
  readonly root: string;
  readonly dataDir: string;
  readonly webviewDir: string;
  readonly dbPath: string;
  private exePath?: string;
  /** Resolved on first use: asking Cargo for its target dir can be slow (rustup may install the pinned toolchain). */
  get exe(): string {
    return (this.exePath ??= defaultReleaseExe());
  }
  readonly port: number;
  /**
   * Where the app's stdout/stderr go (its `log::` output, e.g. the stall watchdog's warnings). Kept beside the
   * profile folder, not in it, so a profile dispose or an app that holds files open can't affect it.
   */
  readonly logPath: string;
  private readonly defaultWindow?: WindowDimensions;
  private readonly firstRun: boolean;
  private isDisposed = false;
  private hasLaunched = false;

  constructor(options?: ProfileOptions) {
    this.root = mkdtempSync(path.join(tmpdir(), "luminous-profile-"));
    this.dataDir = path.join(this.root, "data");
    this.webviewDir = path.join(this.root, "webview");
    this.dbPath = path.join(this.dataDir, "luminous.db");
    this.logPath = `${this.root}.log`;

    mkdirSync(this.dataDir, { recursive: true });
    mkdirSync(this.webviewDir, { recursive: true });

    this.exePath = options?.exe;
    const envPortStr = process.env.LUMINOUS_REMOTE_DEVTOOLS_PORT || process.env.CDP_PORT;
    const parsedEnvPort = envPortStr ? Number.parseInt(envPortStr, 10) : NaN;
    this.port =
      options?.port ??
      (!Number.isNaN(parsedEnvPort) && parsedEnvPort > 0 ? parsedEnvPort : CDP_PORT);
    this.defaultWindow = options?.window;
    this.firstRun = options?.firstRun ?? false;

    // A clone keeps its own library choice; everything else gets the downward defaults.
    if (options?.cloneFrom) {
      try {
        cloneDatabase(options.cloneFrom, this.dbPath);
      } catch (err) {
        rmSync(this.root, { recursive: true, force: true });
        throw err;
      }
    }
    const baseState = options?.cloneFrom ? canonicalView("songs") : DEFAULT_APP_STATE;

    // Pull defaults downward: set the canonical songs view and apply caller overrides
    this.writeAppState({
      ...baseState,
      ...(options?.appState ?? {}),
    });
  }

  /** Whether Luminous is currently running. */
  isRunning(): boolean {
    return isRunning();
  }

  /**
   * Spawns the app process with isolated environment variables and waits
   * until CDP is responding and the page is fully loaded. Resolves to the
   * seconds from spawn to that point (polled every 250ms).
   */
  async launch(options?: LaunchOptions): Promise<number> {
    if (this.isDisposed) throw new Error("Cannot launch a disposed AppProfile.");
    checkPreconditions(this.exe);
    this.hasLaunched = true;

    const existing = process.env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS ?? "";
    // A file, not a pipe: a detached app whose pipe nobody drains would eventually block on a full buffer.
    const logFd = openSync(this.logPath, "a");
    const startedAt = performance.now();
    spawn(this.exe, [], {
      detached: true,
      stdio: ["ignore", logFd, logFd],
      env: {
        ...process.env,
        LUMINOUS_DATA_DIR: this.dataDir,
        LUMINOUS_TEST: "1",
        ...skipFirstRunEnv(this.firstRun),
        LUMINOUS_REMOTE_DEVTOOLS_PORT: String(this.port),
        WEBVIEW2_USER_DATA_FOLDER: this.webviewDir,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
          `${existing} --remote-debugging-port=${this.port}`.trim(),
      },
    }).unref();
    closeSync(logFd);

    const timeoutSec = options?.timeoutSec ?? 60;
    const win = options?.window ?? this.defaultWindow;

    for (let i = 0; i < timeoutSec * 4; i++) {
      await sleep(0.25);
      const cdp = new CdpClient();
      try {
        await cdp.connect(this.port);
        const ready = await cdp.eval(
          "document.readyState === 'complete' && !!window.__TAURI_INTERNALS__",
        );
        if (ready.value === true) {
          const readySec = (performance.now() - startedAt) / 1000;
          if (win) pinWindow(win.width, win.height);
          return readySec;
        }
      } catch {
        // App or devtools port not up yet
      } finally {
        cdp.close();
      }
    }
    throw new Error(
      `Luminous didn't expose a ready page on CDP port ${this.port} within ${timeoutSec}s.`,
    );
  }

  /**
   * Gracefully asks the app to close via WM_CLOSE and waits for process exit.
   * If the app is already stopped, this is a safe no-op.
   */
  async close(timeoutSec = 30): Promise<void> {
    if (!this.hasLaunched || !this.isRunning()) return;
    await closeGracefully(timeoutSec);
    this.hasLaunched = false;
    // The main exe exiting isn't the app being gone: WebView2's processes linger, holding the profile folder
    // open (so it can't be deleted) and skewing the next launch's startup time and CPU.
    for (let i = 0; i < 40 && webviewProcessCount(this.webviewDir) > 0; i++) await sleep(0.5);
  }

  /** Bytes of app output written so far; pass it to {@link stallWarningsSince} to count what came after. */
  logSize(): number {
    return existsSync(this.logPath) ? statSync(this.logPath).size : 0;
  }

  /** Stall-watchdog warnings (`Tokio stall:` / `UI stall:`, stall_monitor.rs) the app logged after `offset`. */
  stallWarningsSince(offset: number): number {
    if (!existsSync(this.logPath)) return 0;
    const text = readFileSync(this.logPath).subarray(offset).toString("utf8");
    return (text.match(/\b(?:Tokio|UI) stall:/g) ?? []).length;
  }

  /**
   * Connects a DevtoolsDriver to this profile's running app instance.
   */
  async connectDriver(timeoutMs = 30_000): Promise<DevtoolsDriver> {
    if (!this.isRunning()) throw new Error("Cannot connect driver while Luminous is stopped.");
    return await DevtoolsDriver.connect({ port: this.port, timeoutMs });
  }

  /**
   * Adds and scans the specified library folders over CDP.
   * The app must be running. Awaits scan completion before returning.
   */
  async scanLibrary(folders: string[]): Promise<void> {
    await using driver = await this.connectDriver();
    for (const dir of folders) {
      await driver.invoke("add_directory", { path: dir });
    }
    await driver.invoke("scan_directories", { force: false });
  }

  /** Writes (or deletes, if value is null) app_state keys in the profile DB. */
  writeAppState(keys: Record<string, string | null>): void {
    if (this.hasLaunched && this.isRunning())
      throw new Error("Refusing to write app_state while Luminous is running.");

    const db = new Database(this.dbPath);
    try {
      db.exec("PRAGMA busy_timeout = 5000");
      db.exec("CREATE TABLE IF NOT EXISTS app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)");
      const stmtDelete = db.query("DELETE FROM app_state WHERE key = ?1");
      const stmtUpsert = db.query(
        "INSERT INTO app_state (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
      );
      db.transaction(() => {
        for (const [k, v] of Object.entries(keys)) {
          if (v === null) stmtDelete.run(k);
          else stmtUpsert.run(k, v);
        }
      })();
    } finally {
      db.close();
    }
  }

  /** Finds a single playable song in the profile DB matching the SQL WHERE clause. */
  findPlayableSong(where: string, ...params: (string | number)[]): SongRecord | null {
    if (!existsSync(this.dbPath)) return null;
    const db = new Database(this.dbPath, { readonly: true });
    try {
      return db
        .query(
          `SELECT ${TRACK_COLUMNS} FROM songs WHERE ${where} AND unavailable = 0 AND cue_path IS NULL`,
        )
        .get(...params) as SongRecord | null;
    } finally {
      db.close();
    }
  }

  /**
   * Finds a single playable song in the profile DB matching the SQL WHERE clause.
   * Alias for findPlayableSong.
   */
  findSong(where: string, ...params: (string | number)[]): SongRecord | null {
    return this.findPlayableSong(where, ...params);
  }

  /** Cues `song` at 0:00 for the next launch as a one-item queue. */
  cue(song: SongRecord): void {
    this.writeAppState({
      last_song_id: String(song.id),
      last_position_nanosec: "0",
      last_playlist_id: "0",
      last_item_uuid: null,
      last_adhoc_song_ids: null,
    });
  }

  /**
   * Closes any running instance and deletes the temporary profile folder.
   * Calling dispose multiple times is an idempotent no-op.
   */
  async dispose(keep = false): Promise<void> {
    if (this.isDisposed) return;
    this.isDisposed = true;

    if (this.hasLaunched && this.isRunning()) {
      try {
        await this.close(10);
      } catch {
        killProcess();
      }
    }

    if (keep) {
      console.log(`[throwaway-profile] kept profile: ${this.root} (app log: ${this.logPath})`);
      return;
    }
    rmSync(this.logPath, { force: true });

    if (existsSync(this.root)) {
      rmSync(this.root, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
    }
  }
}

/**
 * Creates, launches, and optionally seeds/scans a throwaway profile in one call.
 */
export async function startProfile(options?: ProfileOptions): Promise<AppProfile> {
  const profile = new AppProfile(options);
  try {
    await profile.launch({ window: options?.window });

    if (options?.libraryFolders && options.libraryFolders.length > 0) {
      await profile.scanLibrary(options.libraryFolders);
    }

    return profile;
  } catch (err) {
    await profile.dispose(options?.keepProfiles ?? false);
    throw err;
  }
}

/**
 * Runs a scoped callback with a temporary profile, guaranteeing disposal on completion or error.
 */
export async function withProfile<T>(
  options: ProfileOptions | undefined,
  action: (profile: AppProfile) => Promise<T>,
): Promise<T> {
  const profile = await startProfile(options);
  try {
    return await action(profile);
  } finally {
    await profile.dispose(options?.keepProfiles ?? false);
  }
}
