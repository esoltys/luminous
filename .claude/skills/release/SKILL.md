---
name: release
description: Cut a Luminous release by working through docs/RELEASE_CHECKLIST.md
---

Cut release $ARGUMENTS. Versions are `YYYY.M.PATCH` calendar versions; with no argument, the
version is whatever `bun run version:next` prints. `vX.Y.Z` below means `v<YYYY.M.PATCH>`.

[docs/RELEASE_CHECKLIST.md](../../../docs/RELEASE_CHECKLIST.md) is the source of truth — it's
actively maintained. Re-read it before starting. If anything below has drifted from it, the
checklist wins — follow the checklist, but also tell the user what changed and that this file
needs updating to match. Work through it in order:

0. **Cloud check**: if this is running in a cloud/remote environment (not the user's local
   machine), STOP now and tell the user — cutting a release must happen locally.
1. **Worktree check**: `pwd` and `git status --porcelain` — confirm we're in a dedicated release
   worktree (not the main checkout) and it's clean. Abort and tell the user if not. `git fetch
   origin`.
2. **Scope**: `git log <last-tag>..main --oneline`; confirm every user-facing fix has a linked,
   `bug`-labeled issue — file one retroactively (and link the PR) if it's missing. Chore PRs
   do not require an issue and do not need to be listed in the release notes. A commit title often
   shows only the PR number: read `Fixes #N` in the PR body before concluding a fix has no issue.
   The release-notes source is the milestone (`gh issue list --milestone X.Y.Z --state all --limit 300`).
   Also check that third-party integrations (Last.fm, MusicBrainz, Files.fm) still work with the
   shipped keys.
3. **Content**: update the user manual (`docs/user-guide/luminous-user-guide-{EN,FR,DE,ES,IT,RU,UK}.html`) for
   any user-facing changes, editing every guide in the same change. Regenerate screenshots for
   changed views with your own Luminous closed by launching Capture Studio in `esoltys/luminous-store` (`bun run studio`)
   and executing the guide recipes targeting `docs/user-guide/assets/`. Read the resulting PNGs — at least en-CA, en-US and
   ru or uk. Write `docs/release-notes/vX.Y.Z.md` (chores do not need to be listed). Prepare the
   Store listing in `esoltys/luminous-store` as its own PR: compose Store screenshots with Capture Studio,
   update `ReleaseNotes` and captions in every `listing.csv` column, then run a dry run.
   Captures are time-of-day sensitive (greeting and Moment Mix), so start just after a bucket
   boundary and montage-check Home across locales; build the capture exe with
   `CARGO_TARGET_DIR=target`; grep before changing any scene's `tall(...)`; delete the ignored
   `build/` dir afterwards. The checklist has the details.
4. **Verification**: in a fresh worktree run `bun install --frozen-lockfile` first. Then
   `bun run fmt:check`, `bun run check`, `bun run lint:ast`, `bun run test:run`, `cargo test --workspace`
   (from repo root), `bun run audit:cargo`, and `cargo clippy --all-targets -- -D warnings`
   (from `src-tauri/` — zero warnings, including pre-existing ones), a `bun run tauri dev`
   check of new UI in de and ru for overflow (tell the user a window will open and to leave it
   alone, run it on a COPY of the real data dir, free port 1420 first, and check local-time
   behaviour such as the greeting versus the Moment Mix), and the manual QA walkthrough in `docs/TESTING.md` (real-hardware smoke test —
   `cargo test --test smoke_test -- --ignored --nocapture` from `src-tauri/` — plus a
   `bun run tauri dev` exercise of anything specific to this release). Compare memory against
   the previous release on Windows (Luminous closed, a track over 2.5 min loaded; pass the
   upcoming version since the bump hasn't happened yet):
   `bun run tauri build --no-bundle`, `bun run perf:memory -- --app-version X.Y.Z`,
   `bun run perf:chart -- --baseline <previous> --candidate X.Y.Z`; add the rows, chart and
   delta table to `docs/performance/README.md` and look into any private-bytes change beyond ~3%.
   Re-run the previous release's baseline the same day before reading a scan-time delta as a
   regression: scan times drift with the drive.
   Confirm the Security Audit and CodeQL workflows are green on `main`.
5. **Cut it**: `bun run release` (pass the version only to override `version:next`; no `--push` — that would push straight to `main` and
   bypass review) to bump the version, run its own checks, commit, and tag locally on the release
   branch.
6. **PR**: open a PR from the release branch into `main` using the repo PR template. NEVER push
   directly to `main`. If it's a version-bump-only PR, list the issues/PRs it covers in the
   description.
7. **STOP for the user**: pushing the tag starts the signed release build, so it needs their
   go-ahead. Ask the user to review and merge the PR (or to approve you merging it), then, once
   they say go, run the checklist's re-tag sequence yourself, or give it to them if they'd rather
   run it (the local tag from step 5 points at the worktree branch, not `main`'s merge commit, so
   it must be deleted and recreated on `main` before pushing):
   ```bash
   git checkout main && git pull
   git tag -d vX.Y.Z
   git tag -a vX.Y.Z -m "Release vX.Y.Z"
   git push origin vX.Y.Z
   ```
8. **Watch the build**: once the user confirms the tag is pushed, `gh run watch <run-id>
   --exit-status` until **every** job concludes — both platform legs and `flatpak-build` — and
   report back on the signed Linux + Windows bundles and the `.flatpak`.
9. **Post-build**: help edit the draft GitHub release body in from `docs/release-notes/vX.Y.Z.md`,
   leave publishing it to the user, and walk through (don't run unprompted), in this order:
   - the Microsoft Store submission, only AFTER the release is published (the workflow downloads
     the `.msix` with `gh release download`, which cannot see a draft). It lives in the separate private `esoltys/luminous-store`
     repo (`gh workflow run publish-store.yml -f tag=vX.Y.Z` there, plus
     `-f update_screenshots=true` if the listing prep changed anything). Note that `publish-store.yml`
     stages the draft submission (`PendingCommit`); commit it into certification via Partner Center
     or `Complete-ApplicationSubmission`, then check status via `./Get-StoreSubmissionStatus.ps1` from `~/source/luminous-store`
   - installing the build on a real machine per platform (Windows + Linux)
   - confirming the `.flatpak` is attached and `flatpak update org.luminous.music` picks up the
     new version from the shared repo (`docs/FLATPAK.md`); the ref is `.../x86_64/master`
   - refreshing the landing page (landing-page skill) from `origin/main`'s guide assets
   - verifying the in-app updater from an older installed version
   - updating the opendesktop.org listing (new `.deb`/`.rpm` via "Add URL" + changelog entry)
   - closing/linking the resolved GitHub issues and updating the milestone

Before calling the release done, confirm all four hold (CLAUDE.md's Definition of Done): the
release workflow is green, the pushed tag matches `package.json`/`Cargo.toml`, the GitHub
release has the expected artifacts (including a `.msix`/`.msixbundle` and a `.flatpak`), and
the shared OSTree repo at `esoltys.dev/flatpak/` has the new ref (skipped by design if the
shared-repo secrets aren't bootstrapped yet).
