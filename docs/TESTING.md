# Testing

Manual and dev-time testing notes. For automated test commands (Vitest, `cargo test`),
see [AGENTS.md](../AGENTS.md#testing). For "this broke, here's the fix" entries, see
[docs/TROUBLESHOOTING.md](TROUBLESHOOTING.md).

## Manual QA walkthrough

- **Exercise the app from a dev build** (`bun run tauri dev`): import/scan a folder,
  play/pause/seek/volume, create a playlist, edit tags, check the equalizer, and anything
  specific to whatever you changed.
- **Real-hardware smoke test** — real audio device, real playback, tags, playlists, equalizer:
  ```bash
  cargo test --test smoke_test -- --ignored --nocapture
  ```
  (run from `src-tauri/`)

## Test design rules

Each of these describes a test that passed while the bug it named was live.

1. **A setup that makes the hazard impossible proves nothing.** Ask what state the bug needs,
   and check the fixture didn't remove it.
   `test_reconcile_appends_new_matches_and_evicts_stale_without_reordering`
   (`playlist/dynamic.rs`) starts from a populated playlist; an empty one can't show reordering.
   `equalizer_test.rs` cases start with the equalizer enabled. For live-app
   measurements, confirm nothing covers the element (the first-run walkthrough, a modal), and
   that the input is realistic: audio actually playing and not muted, a real library rather
   than an empty one.
2. **Cover every ordering of the actors.** When operations interact (a user drag, a backend
   event, state restore, `library-changed` vs. a playlist edit), list the orderings and test
   each. A test of one ordering says nothing about the others.
3. **Assert from the outside, on values.** Check the resulting state (the reconcile test checks
   titles, UUIDs and positions), not only that `invoke` or a store method was called.
4. **Test the configuration that ships.** If a test must use another configuration, say so in
   the test name.
5. **Report measurements honestly.** Give the sample size, how much of the space was covered,
   and the failure count. "It passed" without those is anecdote. Sweep small spaces
   exhaustively. Tell apart *refused*, *no-op* and *silently wrong*; only the last is a defect.
   (The reconcile test's second pass asserts an explicit no-op.)
6. **Each test sets up the state it measures.** Never rely on an earlier test, step or probe
   having left the app in the right state.
7. **A test that pins a defect is part of the defect.** If fixing a module breaks tests that
   encoded its wrong behaviour, fix the tests. Don't route around the module in its caller.
8. **Every date or time a test depends on comes from a mocked clock or a fixed constant, never the real clock.**
   A test reading the real clock (`Date.now()`, `new Date()`, `jiff::Zoned::now()`) produces different
   values across runs, changes behaviour around midnight or bucket transitions, and fails silently across
   calendar or DST shifts. For example, `SongTable.test.ts` built its fixture with `Date.now() - 15 min`;
   when CI ran at 00:11 UTC the timestamp fell on the previous calendar day and rendered "Yesterday" instead
   of "15 minutes ago". Mock the clock (`vi.useFakeTimers` / `vi.setSystemTime`), pass fixed timestamps,
   or use fixed constants.

9. **Fake the backend with `mockIpc`, not a mock of your own.** `vitest.setup.ts` already mocks `invoke()` to answer from `src/lib/testing/tauriFixtures.ts`.
   Call `mockIpc(reply)` from `src/lib/testing/mockIpc.ts` and return `undefined` for every command the test doesn't care about. Mocking `@tauri-apps/api/core`
   in a test file drops the fixtures, so stores start half-initialized; the setup fails any test file that logs `Failed to initialize`.

## Storybook (component library)

`bun run storybook` serves the component stories at http://localhost:6006; `bun run build-storybook`
writes the static site to `storybook-static/` (CI builds it on every frontend PR). Every push to `main` also publishes it to
https://esoltys.dev/luminous/storybook/ (`.github/workflows/storybook-publish.yml`); the push goes
through `scripts/publish-to-site.sh`, which retries on a stale clone so concurrent site pushes
(Flatpak, accessibility report) cannot fail non-fast-forward. It needs no Tauri
backend and never touches your library, so it is safe to run while the app is open.

- Stories sit beside their component as `<Name>.stories.svelte`, using Svelte CSF (`defineMeta`
  from `@storybook/sveltekit`; Storybook 11 has it built in, so there is no separate addon).
- Title a story `<Group>/<Component>`, picking the group by what the component is for.
  [`.storybook/Introduction.mdx`](../.storybook/Introduction.mdx) describes each group, and
  `scripts/story-titles.test.ts` rejects any other group or a third level.
- When adding a UI component or introducing a new visual state, variant, or mode on an existing one,
  create or update its `<Name>.stories.svelte` in the same PR. CI builds Storybook and runs axe
  accessibility checks (`bun run test:a11y`) on every story, catching issues like contrast or
  target-size regressions before merge.
- Every `invoke()` is answered from `src/lib/testing/tauriFixtures.ts`, the same table the Vitest
  mock uses, so a component behaves the same in a test and a story. A story that needs other data
  sets `parameters: { ipc: { command_name: reply } }`, which wins over the table. On a Docs page
  inline stories share one backend, so such a story also sets `docs: { story: { inline: false } }`
  to get its own frame (Storybook logs an error if it doesn't).
- A command with no fixture logs `[storybook] invoke("…") has no fixture` in the console. Add a
  default to the fixture table when the reply is the same for every story (an empty list, `null`);
  use `parameters.ipc` when it is specific to one story.
- Some stores call the backend as soon as they load (`collectionStore` reads settings and the app
  version, for example), so a story importing any component pulls in more commands than the
  component itself uses. Those calls run before any story's decorator, so `parameters.ipc` can't
  change their replies; only the fixture table can.

## Re-testing the first-run welcome screen / walkthrough tour

To *see* them, launch without `LUMINOUS_SKIP_FIRST_RUN` (see [below](#skipping-the-first-launch-screens-luminous_skip_first_run)) on a fresh profile, or reset a profile as follows. Both are gated by one-off flags in the `app_state` table of your dev database (`welcome_seen`,
`walkthrough_completed`) — once set they won't show again on relaunch. Clear them with:

```bash
sqlite3 <path-to-luminous.db> "DELETE FROM app_state WHERE key IN ('welcome_seen', 'walkthrough_completed');"
```

The db lives at `%APPDATA%\39231EricJamesSoltys.LuminousMusicPlayer\luminous.db` on Windows,
`~/.local/share/org.luminous.music/luminous.db` on Linux (respects `LUMINOUS_DATA_DIR` if set —
see `src-tauri/src/paths.rs`).

> [!WARNING]
> On Windows, `tauri.windows.conf.json` gives dev runs the Store package identifier, so a plain
> `bun run tauri dev` opens the **installed app's real library** and applies any new migrations to
> it, leaving its schema ahead of the released app. Agents and scripted checks must always set
> `LUMINOUS_DATA_DIR` (and `WEBVIEW2_USER_DATA_FOLDER`) to a throwaway profile, as below.

## Testing clean / new app installs (`LUMINOUS_DATA_DIR`)

To test fresh install onboarding, default pins, and first-run experiences without modifying or deleting your real user library, point the app at an isolated directory via the `LUMINOUS_DATA_DIR` environment variable:

- **PowerShell (Windows)**:
  ```powershell
  $env:LUMINOUS_DATA_DIR = "$env:TEMP\luminous-test"
  $env:LUMINOUS_SKIP_FIRST_RUN = "1"   # leave out to see the welcome screen
  bun run tauri dev
  ```

- **Bash (Linux / macOS)**:
  ```bash
  LUMINOUS_DATA_DIR=/tmp/luminous-test LUMINOUS_SKIP_FIRST_RUN=1 bun run tauri dev   # leave out the second variable to see the welcome screen
  ```

This causes Luminous to initialize a brand new `luminous.db`, `covers/`, and `logs/` directory in that location while leaving your primary database completely untouched. To reset between test runs, simply remove that temporary folder or point to a new path.

### Skipping the first-launch screens (`LUMINOUS_SKIP_FIRST_RUN`)

A fresh profile opens on the welcome modal, and its "Get Started" button starts the walkthrough tour. Both cover the view an agent or script is trying to check. Set `LUMINOUS_SKIP_FIRST_RUN=1` in the environment of the app process to start straight in the main window.

| Surface | With `LUMINOUS_SKIP_FIRST_RUN=1` |
| --- | --- |
| Welcome modal | Not shown |
| Walkthrough tour and its auto-resume on later launches | Not started |
| "What's new" modal after an update | Not shown, and `launched_version` is not recorded |
| OneDrive sync setup walkthrough | Not opened |

- **Values**: empty, `0` and `false` (any case) turn it off; any other value turns it on.
- **Nothing is recorded.** The flag hides the screens for that run without setting `welcome_seen`, `walkthrough_seen_steps` or `launched_version` in the profile, so the same profile launched without the flag still shows them. It also keeps those keys out of OneDrive sync.
- **Explicit requests still work.** "Take a quick tour" (Help, library welcome) starts the tour with the flag set.
- **Works in release builds**, unlike remote devtools: it opens no port and exposes no data, and the builds agents check are release builds.
- **Always pair it with `LUMINOUS_DATA_DIR`** (see above): the flag does not isolate the profile.
- `scripts/throwaway-profile.ts` sets it by default. Pass `firstRun: true` to `AppProfile` to check the first-launch screens themselves.

### Test-mode safety guard (`LUMINOUS_TEST=1`)

To prevent automated test runs (`cargo test`, BDD suites, CDP benchmarks, e2e harnesses) from ever reading or mutating a user's real Luminous profile or real music collection, Luminous enforces a test-mode safety guard (`test_guard.rs`).

The guard activates automatically under `cfg(test)` and whenever `LUMINOUS_TEST=1` is present in the environment:
- **Profile Directory Protection**: `Database::new` and `resolve_app_data_dir` refuse to initialize or open any directory matching the default operating system profile path (such as `~/.local/share/org.luminous.music` on Linux or `%APPDATA%\org.luminous.music` on Windows). If a test process attempts to resolve or open the real profile, it fails fast (panicking under `cfg(test)` and returning an error under `LUMINOUS_TEST=1`).
- **Music Library Protection**: Tag writers (`save_song_tags`, `save_file_tags`), lyrics saves, and folder cover artwork sidecar writers refuse write operations targeting files inside the user's real music directories (`~/Music`, `%USERPROFILE%\Music`) or repository fixtures.
- **Allowed Locations**: Tests and scripts must use isolated directories (such as `tempfile::tempdir()` or a designated `LUMINOUS_DATA_DIR`), which operate without restriction.

> [!NOTE]
> On Windows, WebView2 persists `localStorage` (such as last-viewed tabs or navigation state) across sessions in its User Data Directory (`%LOCALAPPDATA%\com.luminous.app\EBWebView`). When testing a genuinely pristine first launch, you can clear `localStorage` via the DevTools console (`Ctrl+Shift+I` -> `localStorage.clear(); location.reload()`) in addition to setting `LUMINOUS_DATA_DIR`.

### Scripted throwaway profiles (`scripts/throwaway-profile.ts`)

For automated scripts driving the real app (benchmarks, screenshots, tutorials), `scripts/throwaway-profile.ts` manages both `LUMINOUS_DATA_DIR` and `WEBVIEW2_USER_DATA_FOLDER` together:
- Creates an isolated temporary directory pair (`data` and `webview`).
- Launches with `LUMINOUS_SKIP_FIRST_RUN=1` so the welcome modal and tour stay out of the way, without marking them seen (`firstRun: true` turns that off).
- Exposes WebView2's remote debugging port (`--remote-debugging-port=9222`).
- Provides helpers (`startProfile`, `withProfile`, `AppProfile`) to launch, wait for CDP readiness, pre-seed or query SQLite `app_state`, cue songs, pin window geometry, and cleanly tear down.

### Scripting contract (`window.__LUMINOUS_SCRIPT__`)

Dev builds and non-release capture builds expose the scripting API that scenes and external capture tools drive. It is a versioned contract:
- `src/lib/scripting/types.ts` is the whole contract, with no imports, so another repo can vendor the file as is. It holds `SCRIPT_API_VERSION`.
- Call `connect(requires, capabilities?)` once before anything else, passing the vendored `SCRIPT_API_VERSION`. It resolves `{ version, capabilities }`, where capabilities are the dotted method paths (`wait.settled`, `dialogs.welcome.show`). It rejects with one message naming the range needed (caret: same major, at least that minor), the running version and any missing capabilities.
- Policy: adding a method bumps minor. Removing or renaming one, or changing its signature or when it resolves, bumps major.
- `src/lib/scripting/contract-history.json` is an append-only ledger of each version's method paths. `contract.test.ts` fails when the live surface doesn't match its newest entry, or when any step recorded in the ledger removes a method without a major bump or adds one without a minor bump. When you change the surface, append an entry. Review enforces what the test can't see: editing the newest entry in place instead of appending, and signature or resolve-condition changes.

### Capture build flavor (`build:capture` and Cargo feature `capture`)

External capture tools and runners can drive a prebuilt non-release binary without requiring a local source checkout:
- **Build the capture flavor locally:**
  ```bash
  bun run build:capture
  cd src-tauri && cargo build --release --features capture,tauri/custom-protocol
  ```
- **Automated CI artifact:** Trigger the manual workflow `Capture Build` (`.github/workflows/capture-build.yml`) via GitHub Actions `workflow_dispatch` to produce an unsigned binary artifact for Windows or Linux.
- **Release gating:** Release, MSIX, and Flatpak builds never enable the `capture` feature or `capture` Vite mode. `src/lib/scripting/release-gating.test.ts` scans the release `build/` assets in release workflows to prove that the scripting API was dead-code eliminated and no scripting symbols leaked into published binaries.
- **Fallback:** Running `bun run dev` in this checkout with `LUMINOUS_REMOTE_DEVTOOLS=true` and a debug exe (`cd src-tauri && cargo build`) remains the supported local development workflow.

### Capture Studio & screenshot generation

Docs and Store screenshots, tutorials, and promotional clips are authored and recorded externally using Capture Studio in `esoltys/luminous-store` (`bun run studio`). Capture Studio connects to Luminous over Chrome DevTools Protocol (CDP), drives the in-app scripting API (`window.__LUMINOUS_SCRIPT__`), and writes generated documentation assets directly into `docs/user-guide/assets/{locale}/screenshots/{light,dark}/`.

- **Scripting Target:** Luminous exposes the versioned in-app scripting engine (`src/lib/scripting/`) in development and capture builds (`bun run build:capture` or `bun run dev`), providing typed access to views, layout, overlays, dialogs, and playback controls.
- **Throwaway Profiles:** For local testing or performance profiling, `scripts/throwaway-profile.ts` boots an isolated instance with its own data dir and devtools port without affecting the user's real database.
- **Workflow (Store screenshots):** run `bun run studio` in the `luminous-store` repository and run the desired store recipes.
- **Workflow (user guide):** the guide screenshots use your real library, not mock data. In `luminous-store`, run `bun run guide -- --exe <capture build exe> --out <this checkout>/docs/user-guide/assets`. It captures every manifest image in each guide locale in light and dark, plus the English-only dynamic slideshow, from a private copy of your `luminous.db` (the copy is scrubbed of scrobbling and Discord keys and never written back; close your own Luminous first, it is single-instance). The empty-library Home runs in a separate empty profile. Narrow a run with `--locale en-CA --scheme dark --name albums`, then run `bun run guide-webp` (the command does it for you) and `bun scripts/guide-manifest.ts`. The scenes live in `studio/scenes/src/guide/`; add one there when a guide image is added to the manifest (`studio/scenes/test/guide-scenes.test.ts` fails when a manifest image has no scene).

### User guide image manifest & validation contract

External screenshot capture tools consume `docs/user-guide/assets/manifest.json` as their declarative contract. The manifest lists every image referenced by the user guides per manual language (`EN`, `FR`, `DE`, `ES`, `IT`, `RU`, `UK`), mapping each language to its corresponding locale asset directory (`en-CA`, `fr-CA`, `de`, `es`, `it`, `ru`, `uk`), guide file, and required screenshots with exact intrinsic pixel dimensions (`width`, `height`).

- **Validation Engine:** `scripts/guide-manifest.ts` defines `validateGuideAssets()`, providing a zero-dependency dimension parser for PNG and WebP files. It validates:
  1. Every image referenced in `luminous-user-guide-*.html` is declared in `manifest.json`.
  2. HTML `width` and `height` attributes match manifest dimensions.
  3. No obsolete or unreferenced images are declared in the manifest.
  4. All referenced images exist on disk across schemes (`dark` and `light`) and formats (WebP and PNG masters).
  5. The actual pixel dimensions of the files on disk match the expected dimensions.
- **Publish Enforcement:** `bun run guide:web` runs `validateGuideAssets()` and exits with code 1 on any mismatch, so a broken or distorted image is never published.
- **Automated Tests:** `src/lib/locales/guide-manifest.test.ts` validates the manifest and assets in CI during `bun run test:run`.

## Testing against a local WebDAV server

To exercise WebDAV sync and playback without a real NAS, serve a folder of the repo's short audio
clips from [wsgidav](https://wsgidav.readthedocs.io) on loopback, with Basic auth so the credential
path is actually used. Copy a few files from `src-tauri/tests/fixtures/audio/` into a scratch
folder (outside the repo), then write a `wsgidav.yaml` beside it. `test-only-password` is a
throwaway value for this loopback server, not a real credential:

```yaml
host: 127.0.0.1
port: 8765
provider_mapping:
  "/": "<absolute path to the scratch folder>"
http_authenticator:
  accept_basic: true
  accept_digest: false
  default_to_digest: false
simple_dc:
  user_mapping:
    "*":
      "tester":
        password: "test-only-password"
        roles: []
```

```bash
uv run --with wsgidav --with cheroot wsgidav --config wsgidav.yaml
```

- **Use an isolated profile** (`LUMINOUS_DATA_DIR`, above) so the test server never lands in your
  real library. Add it under Settings, Sources, or call `save_webdav_server` over devtools; its
  input keys are camelCase (`remotePath`, not `remote_path`).
- **Drive the app** with `bun run monitor-cdp --eval "<js>"`, e.g.
  `window.__TAURI_INTERNALS__.invoke('play_song', { songId })`. Don't overlap sync invocations.
- **Credentials:** song rows must hold the plain URL. Saving a wrong password should make playback
  fail with a 401 toast that names no credentials, and restoring it should play again with no
  re-sync (#1492).
- **Folder-etag skipping (#1483):** stock wsgidav sends no folder etags, so testing that needs a
  custom provider that adds propagating etags.

## Remote devtools for headless/agent debugging

An agent (or a developer without desktop access to the running window) can inspect the live
webview's Console/DOM/Network state without driving the app through WebDriver. This is automatically
enabled in dev builds via `package.json`'s `tauri` script (`LUMINOUS_REMOTE_DEVTOOLS=true`), and is a no-op
in release builds regardless (`remote_devtools_enabled()` in `src-tauri/src/lib.rs`).

Launch the dev server normally:

```bash
bun run tauri dev
```

(Or explicitly pass `LUMINOUS_REMOTE_DEVTOOLS=true` / `$env:LUMINOUS_REMOTE_DEVTOOLS = "true"` if running `tauri dev` directly without `bun run tauri`.)

Then, from a browser (e.g. Claude's Browser pane — `mcp__Claude_Browser__navigate`), open
`http://127.0.0.1:9222`:

- **Linux (WebKitGTK)**: this lists inspectable views; open one to get the full Web Inspector
  (Console/DOM/Network) as a normal webpage.
- **Windows (WebView2)**: `http://127.0.0.1:9222/json` lists Chrome DevTools Protocol targets.
  Each `devtoolsFrontendUrl` points at an `aka.ms` landing page, **not** a working DevTools UI,
  and the Browser pane can't "attach" to a target: it only loads the endpoint as a plain page.
  Instead, navigate the pane to `http://127.0.0.1:9222/json`, then paste
  `scripts/cdp-pane-client.js` into `javascript_tool`. It opens the target's websocket from page
  JS and exposes `cdp.eval(expr)`, `cdp.screenshot()` and raw `cdp.send(method, params)`.

Nothing is exposed unless the env var is set, and it's a no-op in release builds regardless
(`remote_devtools_enabled()` in `src-tauri/src/lib.rs`).

**Limitation**: a browser attached to the inspector frontend sees *that page's own* console via
its own tooling, not Luminous's — to read Luminous's actual console/network/DOM state, read the
Console/DOM/Network panels rendered inside the inspector UI itself (e.g. via a page-text or
screenshot read), not a structured log feed.

### CLI monitoring and diagnostics (`scripts/monitor-cdp.ts`)

For programmatic inspection without opening a browser, use the CDP monitoring script (`bun run monitor-cdp` or `bun run scripts/monitor-cdp.ts`):

```bash
# Check renderer health and event loop latency
bun run monitor-cdp

# Continuous watch mode (reports latency, document.title, and visibility state every 2s)
bun run monitor-cdp --watch

# Evaluate arbitrary JavaScript inside the running WebView2
bun run monitor-cdp --eval "document.title"
bun run monitor-cdp --eval "document.querySelectorAll('canvas').length"

# Each evaluation fails with a timeout error after 15s; allow a slow one longer
bun run monitor-cdp --eval "window.__LUMINOUS_SCRIPT__.wait.visualsSettled(30000)" --timeout 40

# Test window minimization, background responsiveness, and restoration
bun run monitor-cdp --minimize --duration 15
```

This verifies that the WebView2 renderer thread does not lock up during background playback, window occlusion, or minimization (#1052).

