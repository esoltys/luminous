# Performance Baseline

Tracks Luminous's steady-state memory footprint so a PR can be checked against a known baseline
before/after a change, instead of relying on "it feels heavier." See #706.

## Methodology

- **What's measured**: total memory across the app's main process and every child process it
  spawns (e.g. WebView2 renderer/GPU processes on Windows, a WebKitGTK web process on Linux) —
  this matches what a user perceives as "Luminous's memory usage" in Task Manager/`top`, not just
  the thin main process.
- **Numbers reported**: working set (Windows) / RSS (Linux) as the "what's actually resident"
  figure, and private bytes (Windows) / private Pss (Linux, via `/proc/<pid>/smaps_rollup`) as the
  "what's not shared with other processes" figure. Private bytes/Pss is the more meaningful number
  for comparing builds, since working set/RSS includes shared pages (e.g. WebView2 runtime code)
  that don't change with Luminous's own code.
- **Build measured**: a release build (`bun run tauri build --no-bundle`), not the dev server — the
  dev server's Vite/HMR overhead isn't representative of what ships to users.
- **Where it runs**: each source is measured in a throwaway profile (`LUMINOUS_DATA_DIR` and
  `WEBVIEW2_USER_DATA_FOLDER` in a temp folder, managed by `scripts/throwaway-profile.ts`) over the real music library, read in place. The
  build under test creates its own database, so any past release can be measured, and nothing it
  plays or changes reaches the real profile. Rows from these runs have `profile` = `scratch`; rows
  from before #1197 were taken in the developer's own profile and have `real`. Only compare rows of
  the same kind.
- **Held constant between runs**: the window is on screen at a fixed size, the app launches fresh
  into Library → Songs with nothing selected, each scenario settles before sampling, and the
  recorded figure is the median of 5 readings. Each of these moves the numbers on its own: a
  minimized WebView2 reads ~100MB lower than a visible one, and the restored view alone shifted idle
  private bytes by ~26MB between otherwise identical runs. The library still grows over time, so
  compare versions measured back to back on the same day.
- **Peak**: each row also records the highest working set and private bytes polled during the
  scenario (the work, the settle and the samples). Polls are a second or two apart, so a shorter
  spike can slip between them.
- **CPU, startup, stalls and size** (recorded from the 3.0 check on; older rows have these blank):
  - `cpu_percent`: CPU of the whole process tree over the sampling window, as a share of all logical
    cores. Each process counts from its own start, so children that appear or exit mid-run still
    count. After a scan or thumbnail pass it's the settled cost, not the work's.
  - `work_cpu_seconds`: CPU the scan, sync or thumbnail pass itself used, from the start of the work
    to the end of it (the first scan, forced rescan and Albums grid scroll).
  - `startup_seconds`: spawn to a loaded page with the IPC bridge up, polled every 250ms, taken on the
    idle scenario's relaunch over an existing library. The very first launch also creates the
    WebView2 data folder, so it isn't comparable.
  - `stall_warnings`: the stall watchdog's `Tokio stall:` / `UI stall:` log lines during the scenario.
    The watchdog first shipped after 2.6, so this is blank for older builds, not zero.
  - `binary_mb`: the exe's size.
- **A quiet machine**: CPU and startup are far more sensitive to other work than memory is. The script
  refuses to run while `rustc`/`cargo` are running (`--allow-busy` overrides it, and the readings then
  aren't comparable). A cold network library inflated the first scan from 2s to 3 minutes during one
  trial run while two builds were compiling.

## Running it

**Windows**: one command runs every scenario the same way every time and appends one row per
scenario to `docs/performance/performance-history.csv`:

```bash
bun run tauri build --no-bundle
bun run perf:memory -- --app-version 2.6.0 --track "<path to the baseline track>"
bun run perf:memory -- --track "<path>" --sources local,webdav,subsonic
```

`scripts/perf-memory-scenarios.ts` launches the release exe with WebView2's DevTools port open and
triggers each scenario through the same IPC calls the UI makes (Add Folder, Force Full Scan, Sync
Now, Play). The local source uses your profile's watched folders unless you pass `--library`.
Remote servers come from `LUMINOUS_PERF_WEBDAV_*` and `LUMINOUS_PERF_SUBSONIC_*` environment
variables (see the script header), so credentials stay out of the command line and the CSV.
Playback is audible for about a minute per source.

`--track` names the baseline track, which must already be in the library. The decoder's cost
depends on the format, so every version is measured playing the same file: since 2.6 that's
"Nevidal" by Arkona, a 274s FLAC at 44.1kHz/16-bit. The script cues it at 0:00 and stops before
its halfway mark, so it never records a play or scrobble. Pass `--app-version` when measuring
before the version bump, since `package.json` still has the previous version then. It refuses to
run if Luminous is already open or the exe is older than the last app-source commit. A remote
source's copy of the baseline track is matched by title, album and length, so the server must serve
the same file.

To measure an older release, build it in its own worktree and pass that exe with `--exe`. The
staleness check and the CSV's commit column then use that worktree's checkout, not this one.
If your local Cargo config shares one target dir across worktrees (`build.target-dir`), build
both sides with `CARGO_TARGET_DIR=target` so each exe stays in its own checkout: otherwise the
second build overwrites the first, and an exe outside any checkout gets labelled as this one.
Builds before #1197 save window placement in the real profile even in a scratch run; the script
restores that file afterwards.

**Linux**: the scenario script needs WebView2's DevTools protocol, so drive the app by hand and
take each reading with `measure-memory`, keeping the window on screen at a consistent size:

```bash
bun run measure-memory -- --label idle --samples 5 --app-version 2.5.0 --tracks 99 --csv docs/performance/performance-history.csv
```

**Comparing versions**: `scripts/perf-chart.py` (needs `pip install matplotlib`) draws the chart
below and prints the Markdown delta table from the CSV. For each version and scenario it uses the
newest row, so a re-run supersedes an earlier one without deleting history. `--runs N` averages
the newest N runs per version instead, for when a single run is too noisy to judge. It compares
scratch-profile rows by default; pass `--profile real` for the history before #1197:

```bash
bun run perf:chart -- --baseline 2.5.0 --candidate 2.6.0 --runs 2
```

`--trend` instead draws every recorded version as a line (`bun run perf:chart -- --trend --runs 2`),
into `performance-trend.png` for memory and `performance-trend-speed.png` for CPU, startup, scan time
and binary size. It draws scratch-profile rows only; `--include-real` adds the pre-#1197 history as a
separate line, which isn't comparable with the scratch one.

## Scenarios

| Source | Label | What happens |
| --- | --- | --- |
| Local | `initial-scan` | Watched folders added to an empty profile and scanned, including embedded/folder art extraction |
| Local | `idle` | Fresh launch over the scanned library, no playback |
| Local | `after-full-scan` | Forced full rescan run to completion |
| Local | `playback-eq-analyzer` | Baseline track playing with the equalizer and spectrum analyzer on |
| Local | `album-grid` | Fresh launch into Library → Albums, scrolled end to end, which generates every cover thumbnail |
| WebDAV | `webdav-sync`, `webdav-idle`, `webdav-playback` | First sync, idle after relaunch, streamed playback |
| Subsonic | `subsonic-sync`, `subsonic-idle`, `subsonic-playback` | The same against an OpenSubsonic server (e.g. Navidrome) |

## Baseline results

Dates are UTC. Each figure is the newest row for that version/OS/scenario in
`docs/performance/performance-history.csv`, which also has every raw reading. The 2026-09-27 rows are the mean
of two runs each, playing the baseline track.

| Date | App version | OS | Library size | Window | Scenario | Working set (MB) | Private bytes (MB) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-09-02 | 2.0.0 | Windows 11 | 2,375 tracks | not recorded | Idle | 494.9 | 481.3 |
| 2026-09-02 | 2.0.0 | Windows 11 | 2,375 tracks | not recorded | After full scan | 553.7 | 436.5 |
| 2026-09-02 | 2.0.0 | Windows 11 | 2,375 tracks | not recorded | During playback (EQ + analyzer on) | 603.6 | 427.4 |
| 2026-09-02 | 2.0.0 | Linux (CachyOS, WebKitGTK) | 99 tracks | not recorded | Idle | 500.5 | 289.3 |
| 2026-09-02 | 2.0.0 | Linux (CachyOS, WebKitGTK) | 99 tracks | not recorded | After full scan | 486.5 | 275.8 |
| 2026-09-02 | 2.0.0 | Linux (CachyOS, WebKitGTK) | 99 tracks | not recorded | During playback (EQ + analyzer on) | 543.7 | 332.6 |
| 2026-09-25 | 2.5.0 (`1d562877`) | Windows 11 | 2,480 tracks | 1400x900 | Idle | 534.4 | 460.2 |
| 2026-09-25 | 2.5.0 (`1d562877`) | Windows 11 | 2,480 tracks | 1400x900 | After full scan | 547.6 | 479.3 |
| 2026-09-25 | 2.5.0 (`1d562877`) | Windows 11 | 2,480 tracks | 1400x900 | During playback (EQ + analyzer on) | 576.0 | 443.7 |
| 2026-09-27 | 2.5.0 (`a74deadc`) | Windows 11 | 2,620 tracks | 1400x900 | Idle | 491.2 | 432.9 |
| 2026-09-27 | 2.5.0 (`a74deadc`) | Windows 11 | 2,620 tracks | 1400x900 | After full scan | 499.9 | 350.3 |
| 2026-09-27 | 2.5.0 (`a74deadc`) | Windows 11 | 2,620 tracks | 1400x900 | During playback (EQ + analyzer on) | 521.3 | 384.2 |
| 2026-09-27 | 2.6.0 (`b7609915`) | Windows 11 | 2,620 tracks | 1400x900 | Idle | 498.6 | 390.4 |
| 2026-09-27 | 2.6.0 (`b7609915`) | Windows 11 | 2,620 tracks | 1400x900 | After full scan | 504.6 | 352.9 |
| 2026-09-27 | 2.6.0 (`b7609915`) | Windows 11 | 2,620 tracks | 1400x900 | During playback (EQ + analyzer on) | 523.9 | 389.4 |

Process count was 7 in every Windows scenario (main process + 6 WebView2 subprocesses — renderer,
GPU, network, etc. — a fixed cost of the WebView2 runtime, not something Luminous's own code
controls). On Linux, process count varied between 3 and 6: the steady-state tree is the main
process + WebKitNetworkProcess + WebKitWebProcess, with a transient sandboxed `glycin-svg`
image-loader process (launched via `bwrap`) spinning up briefly during cover art rendering. This is
expected — WebKitGTK's process model differs from WebView2's — not a bug or a leak signature.

## Assessment

### 2.0 (2026-09-02)

Windows: private bytes stayed flat-to-slightly-down across scenarios (481 → 436 → 427 MB) rather
than climbing, and working set only grew modestly (495 → 554 → 604 MB) as more code paths
(scanner, EQ, analyzer) got paged in — neither pattern suggests a leak. ~430-480MB of private
memory for a WebView2-based app is in line with what the WebView2 runtime itself typically costs
before counting any of Luminous's own state (a bare WebView2 host process commonly runs
150-300MB), so these numbers look reasonable for the app's scope.

Linux: private bytes are noticeably lower than Windows across the board (289 → 276 → 333 MB vs.
481 → 436 → 427 MB) — expected, since WebKitGTK's runtime footprint is smaller than WebView2's and
this machine's library is much smaller (99 vs. 2,375 tracks). The same flat/non-climbing pattern
holds: no scenario shows unbounded growth. The playback+EQ+analyzer scenario was noticeably
noisier than idle/after-scan on Linux (individual readings ranged roughly 486-640MB working set
before settling), most likely GC/allocation churn from the spectrum analyzer's per-frame typed
array usage in the WebView's JS heap; the reported figure is from two consecutive readings that
had converged. Nothing on either platform warrants a code change.

### 2.5 vs. 2.0 (Windows)

![Memory: 2.5.0 vs. 2.0.0](performance-2.0.0-vs-2.5.0.png)

| Scenario | Private bytes Δ | Working set Δ |
| --- | --- | --- |
| Idle | −21.1 MB (−4.4%) | +39.5 MB (+8.0%) |
| After full scan | +43.2 MB (+9.9%) | −5.7 MB (−1.0%) |
| During playback (EQ + analyzer on) | +16.3 MB (+3.8%) | −26.0 MB (−4.3%) |

No regression shows up, but treat these deltas with caution. The 2.0 readings were single snapshots
taken before the view and window size were held constant, and those two factors alone move the
numbers by as much as the deltas above. An uncontrolled 2.5 run on the same day read 486.5 MB idle
private bytes against 460.2 MB here, which is enough to flip the idle result from +1.1% to −4.4%.
Private bytes still don't climb across scenarios, and the forced full scan of 2,480 tracks took
3.0s. Linux wasn't re-measured for 2.5.

The 2.5 rows are the first taken with every condition held constant, so they're the baseline to
compare future releases against. Two back-to-back scripted runs differed by 2-13MB of private bytes
per scenario, so a change under ~3% is within run-to-run noise. Scratch-profile runs (#1197) allow
a controlled re-run of 2.0.0.

### 2.6 vs. 2.5 (Windows)

![Memory: 2.6.0 vs. 2.5.0](performance-2.5.0-vs-2.6.0.png)

| Scenario | Private bytes Δ | Working set Δ |
| --- | --- | --- |
| Idle | −42.5 MB (−9.8%) | +7.5 MB (+1.5%) |
| After full scan | +2.6 MB (+0.8%) | +4.7 MB (+0.9%) |
| During playback (EQ + analyzer on) | +5.2 MB (+1.4%) | +2.5 MB (+0.5%) |

No regression. Both versions were re-measured back to back on the same library, alternating
2.6, 2.5, 2.6, 2.5, and both played the baseline track. The settled scenarios agree within 1.5%,
and the forced full scan of 2,620 tracks took 3.1s on each.

The idle drop is noise, not an improvement. Idle private bytes jump between two levels from one
launch to the next, about 345MB or 415-450MB, in both versions: 2.6 read 436 then 344, and 2.5 read
415 then 450. After-scan and playback readings don't show this, which points to WebView2's startup
state rather than Luminous. Compare idle private bytes over several runs, or rely on the settled
scenarios.

These 2.5 rows replace the 2026-09-25 ones as the newest 2.5 baseline, so re-running the 2.5 vs. 2.0
comparison now draws on them.

### 3.0 vs. 2.6 (Windows)

![Memory: 3.0.0 vs. 2.6.0](performance-2.6.0-vs-3.0.0.png)

| Scenario | Private bytes Δ | Working set Δ |
| --- | --- | --- |
| Idle | −76.5 MB (−15.4%) | +10.8 MB (+2.3%) |
| After full scan | +27.5 MB (+7.5%) | +8.4 MB (+1.7%) |
| During playback (EQ + analyzer on) | +10.9 MB (+2.9%) | +10.6 MB (+2.0%) |
| First scan (with artwork) | −32.9 MB (−9.1%) | +3.5 MB (+0.7%) |
| Albums grid scrolled (thumbnails) | −76.1 MB (−9.8%) | −56.7 MB (−8.9%) |

Measured on 2026-10-11 from `main` at `a0f1d5b3` (3.0 is pre-release, so `package.json` still says 2.6.0), in scratch profiles over the same 3,247-track library, alternating builds and playing the baseline track. The table is the mean of the newest two runs per version. These are the first scratch-profile rows (#1197), so don't compare them with the 2.5/2.6 `real` rows above.

**Memory.** No regression worth acting on, with one small exception. The Albums grid is lower in every run (about −75 MB private bytes, in line with #1528/#1530). After full scan is the only result past the ~3% noise band in the wrong direction: all five 3.0 runs read 378-402 MB against 353-370 MB for all four 2.6.0 runs, so the +27 MB looks real but small. Idle private bytes jump between launches (2.6.0 has read 376, 479, 490 and 512 MB), so ignore the idle delta; the peak columns are noisy for the same reason. Process count was 7 in every scenario.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 0.0 → 0.1 | | startup 1.4s → 1.4s |
| After full scan | 0.0 → 0.0 | 10.7 → 13.9 | 2.2s → 1.6s |
| Playback (EQ + analyzer on) | 1.1 → 0.8 | | |
| First scan (with artwork) | 0.0 → 0.0 | 10.8 → 13.8 | 2.4s → 1.5s |
| Albums grid scrolled | 0.1 → 0.1 | 3.7 → 14.4 | |

**Speed.** Scans finish about a third faster in wall time (2.4s to 1.5s) by using more CPU (+28%). Startup, idle CPU and playback CPU are unchanged or slightly better, and the stall watchdog logged no warnings in any 3.0 scenario. Two results need a decision:

- **Scrolling the Albums grid costs about 3.9x the CPU** (3.6-4.4 CPU-seconds in every 2.0-2.6 run, 14.0-14.8 in both 3.0 runs). Wall time for the scroll is the same, 9.4s, and memory went down, so this is extra work per thumbnail, not extra time.
- **The binary is 3.2x larger**: 179 MB against 55 MB. The release profile is unchanged. The cause is `docs/user-guide/assets`, 139 MB of user-guide screenshots across the locales that `bun run sync-docs` copies into the frontend build and Tauri embeds in the exe.

### 3.2 vs. 3.1 (Windows)

![Memory: 3.2.0 vs. 3.1.0](performance-3.1.0-vs-3.2.0.png)

| Scenario | Private bytes Δ | Working set Δ |
| --- | --- | --- |
| Idle | +43.3 MB (+10.2%) | −3.7 MB (−0.7%) |
| After full scan | −8.8 MB (−2.2%) | −103.8 MB (−19.3%) |
| During playback (EQ + analyzer on) | −3.8 MB (−1.0%) | −100.1 MB (−18.0%) |
| First scan (with artwork) | +5.8 MB (+1.6%) | +8.7 MB (+1.7%) |
| Albums grid scrolled (thumbnails) | +10.1 MB (+1.4%) | +2.7 MB (+0.5%) |

Measured on 2026-10-27 in scratch profiles over the same 3,616-track library, three runs per version in alternating order, playing the baseline track. 3.1.0 is the `v3.1.0` tag built in its own worktree; 3.2.0 is the release branch before the version bump. The table is the mean of the three runs.

**Memory.** One regression, idle only. Idle private bytes read 411.6, 440.1 and 422.5 MB for 3.1.0 and 452.0, 459.5 and 492.6 MB for 3.2.0, so every 3.2 run is above every 3.1 run. Splitting the idle tree per process over six more launches puts all of it in WebView2's GPU process (244-260 MB → 289-295 MB); the Rust main process is slightly lower (37 → 35 MB) and the renderer is flat. It doesn't carry into the scenarios that follow in the same launch, which are flat or lower, so it isn't a leak or a new resident structure. A bisect step at `528046d8` read 264 and 299 MB in two launches of the same build, so the GPU process varies too much between launches to bisect cheaply, and the cause wasn't pursued. The working-set drops after a scan and during playback come with flat private bytes, so they're pages trimmed by Windows, not memory saved. Run-to-run noise was wider than the usual ~3% on this machine: 3.1.0's own idle readings span 7%.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 0.0 → 0.0 | | startup 0.8s → 0.8s |
| After full scan | 0.0 → 0.0 | 14.8 → 16.0 | |
| Playback (EQ + analyzer on) | 0.8 → 0.7 | | |
| First scan (with artwork) | 0.0 → 0.1 | 17.8 → 15.1 | |
| Albums grid scrolled | 0.1 → 0.0 | 16.1 → 15.9 | |

**Speed.** CPU and startup are unchanged. Scan times are left out: the library is on a network drive, and the same build's scans ranged from under 2s to 228s depending on the drive's cache (3.1.0's first scan took 227.8s in one run and 1.8s in the next), so they say nothing about the code. The stall watchdog logged more warnings during the first scan, 1.0 → 6.7 per run on average, all "Tokio worker blocked … background task" with no IPC nearby. The binary grew 0.3 MB.

### 4.0 vs. 3.2 (Windows)

![Memory: 4.0.0 vs. 3.2.0](performance-3.2.0-vs-4.0.0.png)

| Scenario | Private bytes Δ | Working set Δ | Peak private bytes Δ |
| --- | --- | --- | --- |
| Idle | −5.0 MB (−1.1%) | +30.5 MB (+6.2%) | +25.3 MB (+5.1%) |
| After full scan | +2.4 MB (+0.6%) | +16.4 MB (+3.2%) | −8.6 MB (−1.7%) |
| During playback (EQ + analyzer on) | +1.7 MB (+0.4%) | +12.2 MB (+2.3%) | −8.5 MB (−2.1%) |
| First scan (with artwork) | +14.5 MB (+3.9%) | +11.2 MB (+2.3%) | +40.6 MB (+8.4%) |
| Albums grid scrolled (thumbnails) | +0.1 MB (+0.0%) | +18.1 MB (+3.2%) | +8.9 MB (+1.1%) |

Measured on 2026-11-18 in scratch profiles over the same 3,999-track library, one run per version, playing the baseline track. 3.2.0 is the `v3.2.0` tag built in its own worktree and run the same day; 4.0.0 is the release branch after #2164 merged. Unlike 3.2, these are single runs, so differences inside the usual ~3% are noise.

**Memory.** Steady-state private bytes are flat (within 1%). The first scan reads +3.9% private and +8.4% at peak, which is over the ~3% line but from a single run, and the same-day first-scan time matches 3.2.0, so it wasn't chased further.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 0.1 → 1.6 | | startup 0.5s → 0.6s |
| After full scan | 0.0 → 1.9 | 14.3 → 15.5 | forced scan 1.8s → 2.1s |
| Playback (EQ + analyzer on) | 0.7 → 2.7 | | |
| First scan (with artwork) | 0.0 → 0.4 | 22.9 → 26.0 | 116.0s → 115.9s |
| Albums grid scrolled | 0.0 → 2.0 | 14.3 → 15.0 | |

**Speed.** The first measurement of the 4.0.0 branch found a forced full rescan taking 118.7s against 1.8s on 3.2.0 (#2160), because four background analysis threads decoded whole files alongside the scan. Background analysis now runs on one scheduler that waits for the library to settle and pauses during scans (#2164); the rescan is back to 2.1s and the first scan matches 3.2.0 on the same day. The first-scan time on this machine drifts with the drive's cache (3.2.0 took 2.2s on 2026-10-27 and 116s on 2026-11-18), so only same-day runs are comparable. Settled CPU is higher in every scenario (up to 2 percentage points of the machine), consistent with the analysis scheduler still working through the library during the measurement window; this wasn't investigated further.

### 4.1 vs. 4.0 (Windows)

![Memory: 4.1.0 vs. 4.0.0](performance-4.0.0-vs-4.1.0.png)

| Scenario | Private bytes Δ | Working set Δ | Peak private bytes Δ | Peak working set Δ |
| --- | --- | --- | --- | --- |
| Idle | −21.2 MB (−4.3%) | −8.8 MB (−1.6%) | −29.0 MB (−4.4%) | −5.2 MB (−0.9%) |
| After full scan | −51.7 MB (−11.4%) | +13.9 MB (+2.5%) | +20.6 MB (+3.8%) | +5.6 MB (+1.0%) |
| During playback (EQ + analyzer on) | +24.3 MB (+4.9%) | +18.4 MB (+3.3%) | −18.3 MB (−3.4%) | +19.7 MB (+3.5%) |
| First scan (with artwork) | +20.5 MB (+4.6%) | +15.1 MB (+3.0%) | +37.9 MB (+7.4%) | +22.8 MB (+4.3%) |
| Albums grid scrolled (thumbnails) | +5.3 MB (+0.7%) | +3.7 MB (+0.6%) | +15.6 MB (+1.9%) | +47.2 MB (+7.7%) |

Measured on 2026-11-26 in scratch profiles over the same 4,064-track library, one run per version on the same day, playing the baseline track. 4.0.0 is the `v4.0.0` tag (`342371ee`) built in its own worktree; 4.1.0 is the release branch at `dd2826d6`.

**Memory.** Idle (−4.3%) and after-full-scan (−11.4%) private bytes are lower in 4.1.0, and the Albums grid is flat (+0.7%). First scan (+4.6%, +20.5 MB) and playback (+4.9%, +24.3 MB; peak −3.4%) are slightly above the ~3% single-run noise band, in line with the new radio directory/visualizer state and single-run WebView2 variance.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 2.2 → 0.0 | | startup 1.0s → 0.6s |
| After full scan | 1.6 → 0.0 | 24.4 → 20.0 | forced scan 118.0s → 2.5s |
| Playback (EQ + analyzer on) | 2.6 → 0.8 | | |
| First scan (with artwork) | 0.5 → 0.0 | 24.8 → 34.8 | 121.8s → 236.5s |
| Albums grid scrolled | 1.3 → 0.1 | 18.7 → 15.8 | |

**Speed.** Settled CPU is near zero across idle, scan, and grid scenarios (down from 1.3–2.2% in 4.0.0) and playback CPU dropped from 2.6% to 0.8%, reflecting opt-in background integrity/provenance checks (#2189). Forced full rescan dropped from 118.0s in 4.0.0 to 2.5s in 4.1.0, and startup improved from 1.0s to 0.6s. Binary size grew from 54.6 MB to 60.5 MB. Zero stall warnings in any scenario.

### 2026.12.0 vs. 4.1 (Windows)

![Memory: 2026.12.0 vs. 4.1.0](performance-4.1.0-vs-2026.12.0.png)

| Scenario | Private bytes Δ | Working set Δ | Peak private bytes Δ | Peak working set Δ |
| --- | --- | --- | --- | --- |
| Idle | −34.4 MB (−7.1%) | +16.3 MB (+3.3%) | +21.1 MB (+3.2%) | +22.2 MB (+4.2%) |
| After full scan | −16.8 MB (−4.2%) | −4.3 MB (−0.8%) | −172.0 MB (−26.7%) | −27.8 MB (−4.7%) |
| During playback (EQ + analyzer on) | −11.1 MB (−2.2%) | −5.2 MB (−0.9%) | −14.4 MB (−2.8%) | −4.2 MB (−0.8%) |
| First scan (with artwork) | +137.9 MB (+32.4%) | +92.8 MB (+17.8%) | +59.7 MB (+9.2%) | +90.2 MB (+16.7%) |
| Albums grid scrolled (thumbnails) | +4.6 MB (+0.6%) | +0.4 MB (+0.1%) | +4.9 MB (+0.6%) | −9.1 MB (−1.5%) |

Measured on 2026-12-01 in scratch profiles over the same 4,250-track library, playing the baseline track. 4.1.0 is the `v4.1.0` tag built in its own worktree; 2026.12.0 is the release branch at `76b86f58`. 2026.12.0 was run twice: the first run, against a cold drive cache, took 222.8s for the first scan; the warm rerun, which the table and chart use, took 2.3s against 4.1.0's 2.7s.

**Memory.** Idle (−7.1%), after-full-scan (−4.2%) and playback (−2.2%) private bytes are lower, and the Albums grid is flat. The first-scan row is not a settled reading: with the scan now taking about two seconds, the 20s settle ends while 2026.12.0 is still building Home's new mixes (Daily Mixes, On Repeat, Rewind) and Discover suggestions, which cost a transient +40 MB about 30s after the scan. A diagnostic run with 15 samples instead of 5 (not in the history CSV) showed private bytes settling at 456 MB against 4.1.0's 425 MB, +7%; after a relaunch the same profile is 7% below 4.1.0, so the difference is that session's work rather than a leak.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 0.0 → 0.0 | | startup 0.5s → 0.6s |
| After full scan | 0.1 → 0.0 | 21.4 → 18.0 | forced scan 2.6s → 2.4s |
| Playback (EQ + analyzer on) | 0.7 → 0.8 | | |
| First scan (with artwork) | 0.1 → 0.3 | 21.8 → 19.2 | 2.7s → 2.3s |
| Albums grid scrolled | 0.1 → 0.1 | 14.6 → 17.2 | |

**Speed.** Scans are slightly faster and use less CPU; the Albums grid scroll uses 2.6 more CPU-seconds. Binary size grew from 60.5 MB to 63.1 MB. Zero stall warnings in any scenario.

### 2026.12.1 vs. 2026.12.0 (Windows)

![Memory: 2026.12.1 vs. 2026.12.0](performance-2026.12.0-vs-2026.12.1.png)

| Scenario | Private bytes Δ | Working set Δ | Peak private bytes Δ | Peak working set Δ |
| --- | --- | --- | --- | --- |
| Idle | −4.8 MB (−1.4%) | +0.1 MB (+0.0%) | +3.5 MB (+0.9%) | +15.3 MB (+2.9%) |
| After full scan | −20.4 MB (−5.8%) | −4.7 MB (−0.8%) | −36.9 MB (−8.7%) | −17.5 MB (−2.9%) |
| During playback (EQ + analyzer on) | +1.8 MB (+0.5%) | +0.1 MB (+0.0%) | −10.9 MB (−2.8%) | −0.4 MB (−0.1%) |
| First scan (with artwork) | −9.0 MB (−2.5%) | +2.1 MB (+0.4%) | −25.2 MB (−6.2%) | −12.2 MB (−2.2%) |
| Albums grid scrolled (thumbnails) | −12.3 MB (−2.3%) | −3.5 MB (−0.6%) | +23.2 MB (+4.0%) | +7.3 MB (+1.2%) |

Measured on 2026-12-10 in scratch profiles over the same 4,392-track library, playing the baseline track. 2026.12.0 is the `v2026.12.0` tag (`8717ac57`) built in its own worktree and run the same day; 2026.12.1 is the release branch at `1504cbd9`, run first and again after the baseline (the table and chart use the second run; the first read within 5% of it on every steady-state scenario).

**Memory.** No regression: every private-bytes delta is inside the ~3% noise band except after-full-scan (−5.8%, lower in 2026.12.1). Process count was 7 in every scenario.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 0.0 → 0.1 | | startup 0.6s → 0.6s |
| After full scan | 0.0 → 0.0 | 31.1 → 28.4 | forced scan 132.5s → 132.8s |
| Playback (EQ + analyzer on) | 0.6 → 0.5 | | |
| First scan (with artwork) | 0.1 → 0.1 | 31.6 → 30.9 | 133.3s → 131.6s |
| Albums grid scrolled | 0.0 → 0.1 | 13.4 → 13.9 | |

**Speed.** Scan times match on the same day. Against the 2026-12-01 rows (2.3s) both versions are about 55x slower on this day, so the library's drive state, not the code, moved them; the first 2026.12.1 run, on a cold drive cache, took 263s for its first scan against 132s once warm. Zero stall warnings in any scenario. The binary grew from 63.1 MB to 78.5 MB, matching `docs/user-guide/assets` growing from 175 MB to 261 MB, which Tauri embeds in the exe.

### 2026.12.2 vs. 2026.12.1 (Windows)

![Memory: 2026.12.2 vs. 2026.12.1](performance-2026.12.1-vs-2026.12.2.png)

| Scenario | Private bytes Δ | Working set Δ | Peak private bytes Δ | Peak working set Δ |
| --- | --- | --- | --- | --- |
| Idle | +8.1 MB (+2.4%) | +25.7 MB (+4.9%) | +11.2 MB (+2.8%) | +31.4 MB (+5.8%) |
| After full scan | +13.5 MB (+4.0%) | +9.6 MB (+1.7%) | +19.1 MB (+4.9%) | +1.3 MB (+0.2%) |
| During playback (EQ + analyzer on) | −9.8 MB (−2.6%) | +4.5 MB (+0.8%) | +1.4 MB (+0.4%) | +6.7 MB (+1.2%) |
| First scan (with artwork) | −5.5 MB (−1.5%) | +7.1 MB (+1.4%) | −12.0 MB (−3.2%) | −0.4 MB (−0.1%) |
| Albums grid scrolled (thumbnails) | −3.0 MB (−0.6%) | +11.6 MB (+2.0%) | −38.4 MB (−6.4%) | +4.4 MB (+0.7%) |

Measured on 2026-12-15 in scratch profiles over a 4,407-track library (up from 4,392 tracks on 2026-12-10), playing the baseline track. 2026.12.1 is the previous release baseline from 2026-12-10; 2026.12.2 is the release branch at `f7c27052` (single run).

**Memory.** No regression: four of five scenarios are within the ~3% noise band (Idle +2.4%, First scan −1.5%, Playback −2.6%, Albums grid −0.6%), and After full scan (+4.0%, +13.5 MB to 347.8 MB) remains below 2026.12.0's 354.7 MB and within single-run WebView2 variance. Process count was 7 in every scenario.

| Scenario | CPU, settled (% of machine) | CPU used by the work (CPU-seconds) | Time |
| --- | --- | --- | --- |
| Idle | 0.1 → 0.0 | | startup 0.6s → 0.6s |
| After full scan | 0.0 → 0.0 | 28.4 → 19.7 | forced scan 132.8s → 2.8s |
| Playback (EQ + analyzer on) | 0.5 → 0.7 | | |
| First scan (with artwork) | 0.1 → 0.0 | 30.9 → 35.9 | 131.6s → 246.0s |
| Albums grid scrolled | 0.1 → 0.1 | 13.9 → 13.4 | |

**Speed.** Forced full scan completed in 2.8s (19.7 CPU-seconds vs. 28.4 in 2026.12.1) once the network drive cache was warm; the first scan took 246.0s on a cold drive cache (similar to 2026.12.1's cold run of 263s on 2026-12-10). Startup is unchanged at 0.6s, settled CPU is unchanged, and zero stall warnings were logged in any scenario. Binary size grew from 78.5 MB to 84.6 MB.

### Trend across versions (Windows)

![Memory by version](performance-trend.png)

![CPU, startup and size by version](performance-trend-speed.png)

Every point is a scratch-profile run, the mean of the newest two for that version, over the same 3,247-track library. Private bytes are flat from 2.0 to 3.0 apart from the Albums grid, which has fallen from 795 MB to 698 MB, and the noisy idle and after-scan readings. Working set varies by under 5% in every scenario except the Albums grid. Playback CPU fell from 1.9% in 2.0 to about 1% from 2.5 on, startup stayed at 1.4-1.5s in every version, and scans got faster in 3.0. The CPU the first scan uses rose from 11 to 14 CPU-seconds in 3.0 and the Albums grid scroll from 4 to 14, and the binary tripled in 3.0.

## Shader visualizer over a long session (#3119)

`scripts/perf-visualizer-memory.ts` plays shader presets through long play, preset changes, quick changes, theme switches, resizes and open/close, and writes private bytes per process type to a CSV (usage is in the script header; a full run takes about 2¾ hours, `--scale 0.05` makes a trial).

Measured on 2026-12-22 on Windows 11 with add-on 1.1.0 and 60 shader presets: nothing grew without settling. Totals were about 315 MB with the visualizer never opened, 675 MB over an hour on one preset and 830 MB while changing presets every 3 minutes. Quick changes peaked at 1.9 GB and fell back to about 845 MB. Full numbers are on the issue.

Leaving the visualizer view used to keep its frame loaded (about 890 MB). Since #3151 the frame is released 5 seconds after the view is left: over 20 open/close cycles the total while closed was 404-485 MB, about the same as after switching to the cover view (419-463 MB). Measured the same day with `--only reopen`.

Theme-switching check (#3258), measured on 2026-12-24 on Windows 11 with `--only themes` against the 12-preset theme-adaptive bundle (playing `Luminous/Orbital Crescent`, 0 failed presets): baseline with the visualizer closed was 315-350 MB, 30 rapid System light/dark polarity flips held at 835-908 MB (GPU steady at 261-275 MB), and 30 Dynamic Artwork track switches across contrasting dark and light album covers peaked at 1,490 MB during extraction and crossfades before dropping to 795 MB within 11 seconds and settling at 795-877 MB over 3 minutes (ending at 810 MB; GPU steady at 181-186 MB), matching the ~830-845 MB steady-state band from #3119.

## Candidate areas if numbers look high in the future

- `src-tauri/src/db.rs` — the r2d2 pool caps at 8 connections, each with `PRAGMA cache_size=-32000`
  (32MB), so SQLite's own page cache alone can reach ~256MB in the worst case where all 8
  connections are hot simultaneously. Cover art extraction, analyzer buffers, and the library
  scanner (batched at 300 songs/chunk) are already bounded by design and are not expected to be
  concerns.

## Frontend benchmarks (Vitest)

`bun run test:perf` runs the `src/**/*.benchmark.ts` files with `vite.perf.config.js`. Today that's
`CollectionView.benchmark.ts`, which loads 100,000 mocked tracks and fails if filtering or sorting
averages 500 ms or more. Results are written to `docs/performance/BENCHMARK.md` (gitignored). CI doesn't run
it; run it by hand before and after a change to the collection view.

## Tokio scheduler diagnostics

Tracks scheduler-level questions the memory baseline above can't answer — is an `AppState`
mutex held across blocking I/O, is a task hogging a worker thread on a single poll, is a
background loop's tick getting delayed. See #1002 for the audit this was built for.

The signal is the always-on stall monitor (`src-tauri/src/stall_monitor.rs`, described under
[The always-on watchdog](#the-always-on-watchdog)). This is an A/B tool for checking a specific
fix, not a release-to-release comparison: wall times depend on the machine and library, and it
isn't re-run each release. The memory scenarios above are the release-to-release check.

There used to be an opt-in `tokio-console` Cargo feature for per-task poll and busy-time numbers.
It was removed (#2150): it needed `tokio_unstable`, was never enabled in CI or release builds, and
its `console-subscriber` dependency pulled in the unmaintained `humantime` crate (RUSTSEC-2026-0542).
If a stall needs per-task detail, run a local build with `console-subscriber` added by hand.

### Using it for A/B comparisons

`scripts/perf-scenario-bridge.sh` drives the app's local bridge server (`src-tauri/src/bridge.rs`)
via `curl` so the same scenario can be replayed identically across builds, without GUI automation:

```bash
./scripts/perf-scenario-bridge.sh skip-tracks 50    # POST "next" 50 times in a row
./scripts/perf-scenario-bridge.sh bridge-flood 200  # 200 concurrent GET /health requests
```

`skip-tracks` targets the `Player::next_track()` path (the loudness-settings mutex/blocking-I/O
fix); `bridge-flood` targets the bridge server's connection-concurrency cap. It needs the app
already running (`bun run tauri dev`).

**One-time setup for `skip-tracks`**: it queues the checked-in test fixtures
(`src-tauri/tests/fixtures/audio/`) rather than anything from your personal library, so they need
to already be scanned into the library's DB once before the script can find their song IDs — add
that folder as a watched library folder in the running app (Settings → Library) and let it scan
(near-instant, six tiny clips). The script errors out with this same instruction if it can't find
them. `bridge-flood` doesn't need this — it doesn't touch playback at all.

1. Build/run the "before" version (e.g. `main`, or the commit before a fix) with `bun run tauri dev`
   and run the relevant scenario script against it, counting `Tokio stall:` / `UI stall:` log lines
   (see [The always-on watchdog](#the-always-on-watchdog)).
2. Rebuild on the "after" branch, run the identical script, and compare the counts and the reported
   overshoot in ms.

### First recorded run (2026-09-15)

| Date | App version | OS | Scenario | Runs | Wall time | Scheduler-delay warnings |
| --- | --- | --- | --- | --- | --- | --- |
| 2026-09-15 | 2.0.0 | Linux (CachyOS, WebKitGTK) | `skip-tracks 50` | 3 | 0.607s, 0.693s, 0.626s | 2 (both during crossfade/cover-art work, not the loudness DB read) |
| 2026-09-15 | 2.0.0 | Linux (CachyOS, WebKitGTK) | `bridge-flood 200` | 3 | 0.256s, 0.289s, 0.273s | 0 |
| 2026-09-15 | 2.0.0 | Windows 11 | `skip-tracks 50` | 3 | 2.905s, 2.640s, 2.717s | 0 |
| 2026-09-15 | 2.0.0 | Windows 11 | `bridge-flood 200` | 3 | 2.420s, 2.173s, 2.124s | 0 |

**Windows vs. Linux**: zero scheduler-delay warnings on Windows across all 6 runs (even better than
Linux's 2), so no evidence of scheduler contention on this platform either. Wall times are
consistently higher than Linux's for both scenarios (`skip-tracks 50` ~2.6-2.9s vs. ~0.6-0.7s;
`bridge-flood 200` ~2.1-2.4s vs. ~0.26-0.29s) — this tracks with the two runs being on different
machines with different libraries (2,375 tracks on Windows vs. 99 on Linux, see the memory baseline
table above) and isn't itself a scheduler-latency signal; the watchdog and warning count are the
relevant metric here, not raw wall time, since the script's HTTP/DB round-trip overhead dominates
wall time on both platforms.

**What this is, and isn't**: this was run against the current (post-fix) code only — this branch
already has the `spawn_blocking` and connection-semaphore fixes applied, so it's not a true
before/after comparison; getting one would mean reverting those changes, rebuilding, and
re-running against a live dev session, which wasn't worth the disruption for this pass. What it
does establish: post-fix, `bridge-flood 200` never triggered a scheduler-delay warning across 3
runs (600 requests total) and the server stayed responsive throughout — consistent with (but not
proof of) the connection-semaphore fix working. `skip-tracks 50` did trigger 2 warnings (65ms and
77ms overshoot), but both landed during an auto-crossfade transition and cover-art resolution, not
during the loudness-settings read itself — real audio-pipeline work, not obviously the mutex/DB
issue the fix targeted. Per-task busy/poll numbers (the more precise signal for isolating the
loudness fix specifically) weren't captured here — that needed the `tokio-console` viewer, since
removed. A more conclusive before/after would need the pre-fix commit rebuilt and run through the
identical script.

### The always-on watchdog

`src-tauri/src/stall_monitor.rs` is a dependency-free scheduler-latency signal — it logs a
warning if a 20ms Tokio sleep overshoots by more than 40ms. Each warning names the likely cause (a
plain OS-thread probe running alongside tells a blocked Tokio worker apart from the whole process
being starved, and system CPU pressure marks a stall within a few seconds of contention as
inconclusive, since contention delays Tokio wakes far more than that one thread) and the IPC
commands dispatched around the stall. It also warns when a synchronous
command blocks the main thread for 32ms or more. It correlates rather than naming the exact task,
but runs in every build with no special flags or features.

It's just a `log::warn!` call, so it shows up like any other backend log line:

```bash
bun run tauri dev
```

Watch the terminal for lines containing `Tokio stall:` or `UI stall:` while you run
`scripts/perf-scenario-bridge.sh` (or drive the app by hand) — the default log level (`info`, see
`env_logger::Builder` in `run()`) already includes `warn`, so no `RUST_LOG` override is needed.
Each line reports the overshoot in ms, the likely cause, and the nearby IPC commands.

For an A/B comparison, redirect to a file and count occurrences over an
identical run of the scenario script on each build:

```bash
bun run tauri dev 2>&1 | tee /tmp/luminous-dev.log &
./scripts/perf-scenario-bridge.sh skip-tracks 50
grep -c "Tokio stall:" /tmp/luminous-dev.log
```

Fewer (or zero) hits on the "after" build than the "before" build is evidence the fix reduced
scheduler contention. A silent run either way isn't proof of nothing changed, though — the 40ms
threshold only fires on fairly gross stalls, so it can't confirm a change that shaves only a few
milliseconds rather than removing an outright pileup.

## Large-library unchanged scan benchmark

`src-tauri/tests/scan_perf_test.rs` measures `ScanReport` phase timings (`discovery_ms`,
`partition_ms`, `tag_read_ms`, `missing_check_ms`, `total_ms`) on a 20,000-file unchanged library:

```bash
cargo test --release --test scan_perf_test -- --ignored --nocapture
```

- `LUMINOUS_PERF_FILE_COUNT`: override the synthetic `.mp3` track count (default `20000`).
- `LUMINOUS_PERF_LIBRARY_DIR`: scan an existing directory (e.g. a NAS or network share) in place
  instead of generating synthetic files in a temp directory.

### 20k-track baseline vs. stat-cost optimization (#2353)

Measured on Windows 11 (local NVMe SSD, 20,000 synthetic `.mp3` tracks + 2,000 non-audio files,
median of 3 unchanged scans after initial index):

| Phase | Before (median) | After (median) | Delta |
| --- | --- | --- | --- |
| `discovery_ms` | 593 ms | 128 ms | −78.4% (4.6x faster) |
| `partition_ms` | 403 ms | 194 ms | −51.9% (2.1x faster) |
| `total_ms` | 1,916 ms | 1,253 ms | −34.6% (1.5x faster) |

## Musical analysis accuracy (BPM & key)

See [musical-analysis-accuracy.md](musical-analysis-accuracy.md) for the tagged-library benchmark
(`luminous-analysis` `compare_tags` example) and version-over-version BPM/key detection accuracy.

