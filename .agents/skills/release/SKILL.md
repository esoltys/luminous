---
name: release
description: Cut a Luminous release by working through docs/RELEASE_CHECKLIST.md
---

Cut release $ARGUMENTS. Versions are `YYYY.M.PATCH` calendar versions; with no argument, the
version is whatever `bun run version:next` prints. `vX.Y.Z` below means `v<YYYY.M.PATCH>`.

[docs/RELEASE_CHECKLIST.md](../../../docs/RELEASE_CHECKLIST.md) is the source of truth — it's
actively maintained. Re-read it before starting. If anything below has drifted from it, the
checklist wins — follow the checklist, but also tell the user what changed and that this file
needs updating to match.

## Orchestrator Role & Concurrency Rules

Act as a **lean orchestrator**. Keep only the release state (`X.Y.Z`, `<last-tag>`, `<previous>`,
phase status, PR/run URLs, and concise sub-agent summaries) in this conversation, and persist a
gitignored checkpoint file (`.release-state-vX.Y.Z.md` in the release worktree root) after each
phase so any resumed or new session can skip already-completed steps. Delegate heavy, multi-file,
or log-heavy phases to sub-agents, and require every sub-agent to:
- Run on the mid-tier model (Sonnet 5.5): in Claude Code pass `model: "sonnet"` on each Agent
  call; in Antigravity pick the same model in the sub-agent's model setting. Left unset, Claude
  Code sub-agents inherit the orchestrator's model. The orchestrator stays on the session's model.
- Edit the release worktree directly, never a branched/isolated workspace (Antigravity:
  `Workspace: "inherit"`; Claude Code: omit `isolation`); `scope-auditor` may run read-only.
  Verify `pwd` is the release worktree first.
- Write verbose logs to a scratch file if needed and return **only** a fixed 4-field summary:
  `status` (pass/fail), `filesChanged`, `links` (PRs/issues/runs), and `blockers`.

**Strict serialization rules (never violate these):**
1. **Heavy job lock**: `cargo test`, `cargo clippy`, `cargo check`, `bun run check`,
   `bun run test:run`, `bun run lint:ast`, and `bun run tauri build` **cannot run in parallel**.
   Run all heavy commands sequentially inside a single sub-agent, wrapped on Windows with
   `pwsh -NoProfile -File C:\Users\ericj\.claude\luminous-heavy.ps1 <command>`. Never spawn
   multiple sub-agents that run Cargo or Bun test/check suites concurrently.
2. **Exclusive `target/`, port 1420, and Luminous window**: Capture Studio
   (`esoltys/luminous-store`), `bun run tauri dev`, and `bun run tauri build --no-bundle` (perf)
   all share `CARGO_TARGET_DIR=target` and/or launch Luminous. Run **at most one** of these at a
   time, and never concurrently with the heavy verification suite.
3. **File partitioning**: Do not let two sub-agents edit the same files concurrently.
4. **Target-dir ordering**: Run `Capture Studio` → `Verification` → `tauri dev` →
   `tauri build --no-bundle` (perf) → delete `build/` → `bun run release` in that order to avoid
   redundant Cargo rebuilds and artifact overwrites in `CARGO_TARGET_DIR=target`.

| Can run in parallel | Must run strictly sequentially |
|---|---|
| Scope audit (`git log`, `gh pr/issue`), CI status check (`audit.yml`, `codeql.yml`) | `verification-runner` heavy checks (one command at a time via `luminous-heavy.ps1`) |
| Text-only edits in distinct files: `docs/release-notes/vX.Y.Z.md`, `docs/user-guide/*.html`, `esoltys/luminous-store` `listing.csv` copy | Capture Studio (`bun run studio`), `tauri dev` UI/QA check, `tauri build --no-bundle` perf run |
| Post-release: `landing-page` skill and `store-publisher` (different repos) | `bun run release`, PR merge, re-tagging `main`, `gh run watch` |

---

## Phase 0 & 1: Preflight (Orchestrator)

1. **Cloud check**: if running in a cloud/remote environment (not the user's local machine), STOP
   now and tell the user — cutting a release must happen locally.
2. **Worktree check**: `pwd` and `git status --porcelain` — confirm we're in a dedicated release
   worktree (not the main checkout) and it's clean. Abort and tell the user if not. Run
   `git fetch origin`, resolve `X.Y.Z` via `bun run version:next` (unless `$ARGUMENTS` overrides it)
   and `<last-tag>` (`git describe --tags --abbrev=0 origin/main`).
3. **Dependencies**: in a fresh worktree, run `bun install --frozen-lockfile` first.

## Phase 2: Scope & CI Audit (Parallel Read-Only Sub-Agents)

Launch these read-only checks in parallel:
- **Sub-agent `scope-auditor`**:
  - Run `git log <last-tag>..main --oneline`. Confirm every user-facing fix has a linked,
    `bug`-labeled issue — read `Fixes #N` in the PR body (`gh pr view N --json body`) before
    concluding a fix has no issue. Chore PRs do not require an issue or release-notes entry.
  - Pull the release-notes source: `gh issue list --milestone X.Y.Z --state all --limit 300 --json number,title,labels`.
    Flag any PR mistakenly carrying the milestone.
  - Check that third-party integrations (Last.fm, MusicBrainz, Files.fm) still work with the
    shipped keys.
  - Confirm the Security Audit (`audit.yml`) and CodeQL (`codeql.yml`) workflows are green on `main`.
  - Return: grouped milestone issue list for release notes, any missing-issue PRs, integration
    status, and workflow status.

If `scope-auditor` flags missing `bug`-labeled issues, file them retroactively and link the PRs
before drafting release notes.

## Phase 3: Content & Store Prep

### 3a. Text Updates (Parallel Sub-Agents, distinct files)
Once `scope-auditor` returns the milestone list, these text-only sub-agents may run in parallel:
- **Sub-agent `release-notes-writer`**: write `docs/release-notes/vX.Y.Z.md` from the milestone
  issues (chores do not need to be listed).
- **Sub-agent `user-guide-updater`**: update
  `docs/user-guide/luminous-user-guide-{EN,FR,DE,ES,IT,RU,UK,PT,HI,ZH,AR}.html` for any
  user-facing changes, editing every guide in the same change and quoting button/menu names
  exactly as that locale's catalog shows them (`docs/TRANSLATIONS.md`).
- **Sub-agent `whats-new-writer`** (in `esoltys/esoltys.github.io`, `luminous/updates/`, its own PR):
  - Draft the English highlights file `luminous/updates/X.Y.Z.md` from the milestone issues
    following the "What's New text" rules in `docs/RELEASE_CHECKLIST.md` (up to 10 items, features
    first, then the summary line with the issue count), using the What's New voice:
    - **Non-technical, user-facing**: plain, benefit-oriented copy for listeners — no developer
      jargon, internal component names, or GitHub issue/PR links (`#N`).
    - **Sorted by user-perceived importance**: lead with the most noticeable, high-value
      changes for users.
    - **Section headers**: group under `## Microsoft Store:` (for Store-only highlights such as
      add-on themes, when applicable) and `## All Versions:`, formatted as
      `- **Short Title:** Concise summary.`.
    - **Optional localized hero image**: add a standalone `![Localized alt text](X.Y.Z.png)` line
      (or `X.Y.Z.<locale>.png`, or an `https://` URL); relative paths resolve against
      `https://esoltys.dev/luminous/updates/`. Displayed at `448px` wide with `rounded-xl` corners —
      target **`16:9`** (`960×540`–`1200×675px` source for HiDPI) or **`2:1`**. Omit for locales
      without an image.
  - **STOP for user approval** of the English copy before translating.
  - Once the user approves the English copy, translate it into every supported locale
    (`X.Y.Z.{ar,de,es,fr,fr-FR,hi,it,pt-BR,ru,uk,zh-Hans}.md`), verify all files exist and are
    up to date, and open a PR in `esoltys/esoltys.github.io`.

### 3b. Capture Studio & Store Listing (Serialized `target/` / Luminous window)
Run **after** `user-guide-updater` (or with no other Cargo/Luminous task active), with the user's
own Luminous closed:
- **Sub-agent `capture-studio-runner`** (in `esoltys/luminous-store` via `bun run studio`):
  - Execute guide recipes (`guide-*`) targeting `docs/user-guide/assets/<tag>/screenshots/{light,dark}/`
    and compose Store screenshots/artwork into `assets/<locale>/screenshots/` and `assets/<locale>/artwork/`.
  - Pitfalls: start just after a Daypart bucket boundary (05:00, 12:00, 17:00, 21:00) and
    montage-check Home across locales (ImageMagick); check the first scene of the first locale for
    `"Loading your library…"`; build capture exe with `CARGO_TARGET_DIR=target`; grep before
    changing any scene's `tall(...)`; raise scene + manifest together if an Integrations handle card
    is cropped; **delete the ignored `build/` dir afterwards** (or `release-gating.test.ts` fails).
  - Read resulting PNGs (at least `en-CA` and `ru` or `uk`), then run `bun run guide-webp` and
    `bun scripts/guide-manifest.ts`.
- **Sub-agent `store-listing-updater`** (in `esoltys/luminous-store`, its own PR; run after
  `release-notes-writer` so it can reuse `docs/release-notes/vX.Y.Z.md`):
  - Write `ReleaseNotes` from `docs/release-notes/vX.Y.Z.md` following the "What's New text"
    rules in `docs/RELEASE_CHECKLIST.md`, and update captions in every
    `listing.csv` column, verify `Description` and `Feature1..N` (`en-us` uses US spelling), and
    run the `ConvertTo-Pdp.ps1` + `New-SubmissionPackage` dry run.

## Phase 4: Automated Verification (Single Serialized Sub-Agent)

Launch **one** sub-agent `verification-runner` to run the entire Phase 4 suite sequentially via a
single `luminous-heavy.ps1` lock acquisition on Windows:
```bash
pwsh -NoProfile -File C:\Users\ericj\.claude\luminous-heavy.ps1 bun run verify:release --smoke --keep-going --log <scratch>/verify-release.log
```
This runs `fmt:check`, `check`, `lint:ast`, `test:run`, `cargo test --workspace`, `audit:cargo`,
`cargo clippy --all-targets -- -D warnings` (zero warnings, including pre-existing ones — fix any
encountered), and `cargo test --test smoke_test -- --ignored --nocapture` (real-hardware smoke
test). The script logs full output to the log file and prints one-line `[PASS]` / `[FAIL]`
summaries; the sub-agent returns those summaries plus only the failing excerpts if any step fails.

## Phase 5: Manual UI, Local-Time & Performance Checks (Serialized)

Run sequentially **after** `verification-runner` completes:

1. **UI & Local-Time QA** (Orchestrator or `ui-qa-runner`):
   - **Tell the user first** that a window is about to open and to leave it alone.
   - Check port 1420 is free (`Get-NetTCPConnection -LocalPort 1420` — check command line before
     killing any leftover Vite).
   - Run `bun run tauri dev` with `CARGO_TARGET_DIR=target` on a **COPY** of the real data dir
     (`LUMINOUS_DATA_DIR`; real data is in
     `%APPDATA%\39231EricJamesSoltys.LuminousMusicPlayer` — never touch the real profile).
     Set `LUMINOUS_SKIP_FIRST_RUN=1` too, so a fresh profile or the new version's what's-new modal
     doesn't cover the view; leave it unset when the release changes the welcome screen, the tour or
     the what's-new modal itself (`docs/TESTING.md`).
   - Inspect new UI in `de` and `ru` for overflow/truncation, verify local-time behaviour (Home
     greeting, Moment Mix name, and Daypart buckets agree), and exercise anything specific to this
     release (`docs/TESTING.md`). Close when done.
2. **Performance Comparison** (Sub-agent `perf-runner`, Windows, Luminous closed, >2.5 min track
   loaded; pass upcoming `X.Y.Z` since bump hasn't happened yet):
   - Run `bun run tauri build --no-bundle` (via `luminous-heavy.ps1`), then
     `bun run perf:memory -- --app-version X.Y.Z` and
     `bun run perf:chart -- --baseline <previous> --candidate X.Y.Z`.
   - Add rows, chart, and delta table to `docs/performance/README.md`. Investigate any
     private-bytes change beyond ~3%.
   - Before reading a scan-time delta as a regression, re-run the previous release's baseline the
     same day (a baseline worktree built with `CARGO_TARGET_DIR=target`, passed with `--exe`);
     hand `git worktree remove` for that baseline worktree to the user.

## Phase 6: Cut & PR (Orchestrator)

1. Confirm no ignored `build/` directory remains from Capture Studio, then run `bun run release`
   (pass version only to override `version:next`; **never** pass `--push`) to bump version, run
   its own checks, commit, and tag locally on the release branch.
2. Open a PR from the release branch into `main` using the repo PR template (no `--milestone`; AI
   attribution is best left out, see AGENTS.md). If it's a version-bump-only PR, list the issues/PRs it covers in the
   description.
3. **STOP for the user**: pushing the tag starts the signed release build, so it needs their
   go-ahead. Ask the user to review and merge the PR (or approve you merging it once all CI checks
   pass). Once merged and approved, run (or hand them) the re-tag sequence on `main`:
   ```bash
   git checkout main && git pull
   git tag -d vX.Y.Z
   git tag -a vX.Y.Z -m "Release vX.Y.Z"
   git push origin vX.Y.Z
   ```

## Phase 7: Watch Build & Post-Build

1. **Watch the build**: once the tag is pushed, `gh run watch <run-id> --exit-status` until
   **every** job concludes — both platform legs and `flatpak-build` — and report back on the
   signed Linux + Windows bundles and `.flatpak`.
2. **GitHub Release**: help edit the draft GitHub release body from `docs/release-notes/vX.Y.Z.md`,
   and leave publishing it to the user.
3. **Post-publish** (walk through — do not run unprompted; `store-publisher` and `landing-page`
   can run in parallel once the GitHub release is published):
   - **Sub-agent `store-publisher`** (only **after** the GitHub release is published, in
     `esoltys/luminous-store`): run `gh workflow run publish-store.yml -f tag=vX.Y.Z` (plus
     `-f update_screenshots=true` if Store listing prep changed anything) and watch it. Stage hits
     `PendingCommit`; commit into certification via Partner Center or
     `Complete-ApplicationSubmission`, then verify via `./Get-StoreSubmissionStatus.ps1` from
     `~/source/luminous-store`.
   - **Sub-agent `landing-page`** (follow `.agents/skills/landing-page/SKILL.md`): refresh
     `esoltys.dev/luminous/` (all eleven languages) from the release tag's guide assets and release notes.
   - **User-verified steps**:
     - Install the build on a real machine per platform (Windows + Linux).
     - Confirm `.flatpak` is attached and `flatpak update org.luminous.music` picks up the new
       version from the shared repo (`docs/FLATPAK.md`, ref `.../x86_64/master`).
     - Verify the in-app updater from an older installed version and confirm the What's New modal
       markdown files (`esoltys.dev/luminous/updates/X.Y.Z.md` and all locale variants) are live
       and up to date.
     - Update the opendesktop.org listing (new `.deb`/`.rpm` via "Add URL" + changelog entry).
     - Close/link resolved GitHub issues and update the milestone.

Before calling the release done, confirm all four hold (CLAUDE.md's Definition of Done): the
release workflow is green, the pushed tag matches `package.json`/`Cargo.toml`, the GitHub
release has the expected artifacts (including a `.msix`/`.msixbundle` and a `.flatpak`), and
the shared OSTree repo at `esoltys.dev/flatpak/` has the new ref (skipped by design if the
shared-repo secrets aren't bootstrapped yet).
