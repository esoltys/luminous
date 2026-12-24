---
name: landing-page
description: Update the Luminous landing page (esoltys.dev/luminous/) for a new release — screenshots from the guide captures, version, copy and llms.txt — in all eleven languages
---

Update the landing page for release $ARGUMENTS (e.g. `2026.12.2`; if omitted, use the version in
`package.json`). Always use the full `YYYY.M.PATCH` version.

The page lives in a **different repo**: `esoltys/esoltys.github.io`, under `luminous/`. Its
`.agents/AGENTS.md` ("Luminous landing page" section) is the source of truth for the page's
structure and i18n rules — re-read it before starting; if it disagrees with this file, it wins
and you should tell the user this skill needs updating. Inputs come from this repo:
`docs/release-notes/vX.Y.Z.md` and `docs/user-guide/assets/`.

Run this after the release PR has merged, so the screenshots and notes on `origin/main` are the
released ones.

## 1. Set up

- `git fetch origin` in both repos.
- Site: work in a worktree branched from `origin/main`, never in its main checkout. All changes
  ship via PR.
- Captures: use a checkout of this repo at the release, e.g.
  `git worktree add --detach .claude/worktrees/landing-captures vX.Y.Z`. Don't use a checkout that
  predates the recapture.
- Read `docs/release-notes/vX.Y.Z.md`, and in the site repo `luminous/index.html` and
  `luminous/llms.txt`.

## 2. Screenshots

From the site worktree (needs ImageMagick):

```bash
bun scripts/import-luminous-screenshots.ts <captures checkout>
```

It reads which images the page shows and imports each one in every language, light and dark, plus
the slideshow frames. Don't copy images by hand or match them by name: the page's `home` image is
the `landing-home` capture (info sidebar pinned open, wider left navbar), **not** the guide's `home`.

It changes nothing if a capture is missing, an English capture's size differs from its `<img>`, or
the checkout is older than the page. To fix:

- **Missing capture:** it has to be captured, not substituted. Captures come from `bun run guide` in
  `esoltys/luminous-store`; see the screenshot step in `docs/RELEASE_CHECKLIST.md`.
- **Size changed:** look at the new capture, then update `width`/`height` on its `<img>` tags (light
  and dark).
- **Unknown image, or a visualizer added or removed:** update the tables at the top of the script and
  the frames in `index.html` together.

Then look at the images:

- It lists images that didn't change. Home always changes between captures, so an unchanged `home`
  means it wasn't captured again.
- Home (`landing-home`): the info sidebar shows artist information, Wikipedia, concerts and Discover
  artists, and the connected player's name isn't cut off. Check one right-to-left language (AR) too.
- Genres: expanded cards, sorted by song count, highest first, with the artist tags grouped the way
  the user has them.

## 3. Version

The release version appears in four places, and `check-site.ts` fails if they disagree:

- `luminous/index.html`: the JSON-LD `"softwareVersion"` and the `download.release` line
- `download.release` in every `luminous/i18n/<lang>.js`
- `luminous/llms.txt`

The home page `index.html` shares the `SoftwareApplication` `@id`; fields both pages declare must
match.

## 4. Copy

There is no "What's New" section on the page. Check these for anything the release changed:

- **"Built for your collection" cards** (`highlights.*`): short points grouped under "Enjoying your
  music", "Looking after your library" and "Wherever you are". Add a point only for something a
  listener would look for, and put it under the heading it matches.
- **Feature rows and grid** (`features.*`): fix anything the release made untrue, and check every
  number and list (radio stations, visualizers, languages) against the app.
- **Images' `alt` text**, if what they show changed.
- **"Why Luminous" cards** (`why.*`) and **switching cards** (`switching.*`): claims about privacy,
  files, price, imports, artwork names and scrobbling.
- **Download notes** (`download.*`): the privacy note names Settings › Integrations as the app does in
  each language and lists what the Offline switch stops; the first-launch note says the portable ZIP
  is not code-signed. **Support block** (`cta.support*`): the free promise, the add-ons sentence and
  the Ko-fi and PayPal links.
- **Comparison page** (`luminous/compare/`, `compare.*`): fix any Luminous cell the release changed.
  Check another player's cell on that player's own site before changing it, and update
  `compare.checked`. Its header and footer repeat the landing page's; change both.

Write it in the Luminous voice: `VOICE.md` and `GUIDE.md` in the `luminous-posts` repo. Say what the
listener gets to do, in plain words, not a list of features and formats. When you edit a section,
bring the whole section in line with the guide, not just the line you came for. Propose larger copy
changes to the user before writing them.

## 5. Translations

English lives only in the markup. Every `data-i18n` / `data-i18n-html` key needs a real translation
in all ten `luminous/i18n/<lang>.js` files (`fr`, `de`, `es`, `it`, `ru`, `uk`, `pt`, `hi`, `zh`,
`ar`); delete keys the markup no longer uses. Reuse the terms already in each file and in that
language's app catalog, keep its register, and leave proper nouns (Flatpak, Opus, MusicBrainz Picard)
as they are. Tell the user which languages have new text no native speaker has checked.

## 6. `luminous/llms.txt`

- Update "Latest release" in the summary.
- Add a `## What's New in X.Y.Z` list above the previous one (more detail than the page is fine
  here). Keep the two most recent.
- Update the feature sections for anything new or no longer true, and check "Tech Stack &
  Architecture" against AGENTS.md.

## 7. Verify

```bash
bunx html-validate index.html luminous/index.html luminous/compare/index.html
bun scripts/check-site.ts
```

Serve the site over HTTP (`main.js` is an ES module, so `file://` won't run it):
`uv run python -m http.server 8765` from the site root, then open
`http://localhost:8765/luminous/` and **look at it**: the hero, the cards, Genres and the visualizer
slideshow, and `luminous/compare/`, at desktop and phone widths, light and dark, in English, Arabic (right-to-left) and one
more language. The console should show no "Missing … translation" warnings.

## 8. Ship

- `git status --short`: only `luminous/` files should change, plus the import script or
  `.agents/AGENTS.md` if you had to update them. Commit
  `feat(luminous): update landing page for X.Y.Z`.
- Show the user the local preview before opening a PR.
- **No AI attribution anywhere** (AGENTS.md → Branching & PR Rules): no commit trailers, no
  "Generated with" lines or session links in the PR body. After opening the PR, re-read its body —
  tools can append a footer automatically — and edit it out.
- PR against the site's `main`: what changed and how it was verified. The site's checks must pass;
  GitHub Pages deploys on merge, and Cloudflare can serve old images for up to four hours.
- Remove the captures worktree.
