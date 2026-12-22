# User Guide

Moved out of `AGENTS.md`; read this before editing the in-app manual.

- The in-app Help view loads the user manual from `docs/user-guide/`: one `luminous-user-guide-{EN,FR,DE,ES,IT,RU,UK,PT,HI,ZH,AR}.html` per UI language plus shared `guide.css` / `guide.js`. It is plain HTML/CSS/JS maintained in this repo — edit it directly.
- Update every guide together in the same change, like locale strings.
- Every `h2` and `h3` has an `id`, the same in all 11 guides: it is the link to that heading on the website. Give a new heading a short English slug, and keep an existing one when rewording. The website build fails on a missing or mismatched id.
- Write it in the Luminous voice (`VOICE.md` in the `luminous-posts` repo): a friendly person helping you enjoy your own collection. Plain second person, invitational headings ("Bring in your collection", "Dress it up to match your mood"), no eyebrow label above a heading, no marketing intensifiers. UI labels, shortcuts and search syntax stay exact.
- Name controls by their on-screen label, never UI-designer terms such as "pill". Prefer a close crop of the relevant part of the window to a full-window screenshot.
- Structure: when adding or reorganizing a section, use the `esoltys-skills:diataxis-*` skills (`diataxis-audit` first for a reorganization). Keep each section to one form: a lesson, a task, a lookup, or an "About" discussion.
- Specs go in a "Tech Info" sidebar (`<aside class="tech-info">` after its text, both inside `<div class="with-tech">`), following "Tech Info sidebars" in `VOICE.md`. The main text never refers to one and reads complete without it.
- It must work offline: no CDN scripts, web fonts or other remote requests. Colours come from the app's theme variables (`guide.js` mirrors them from the parent window), so don't hard-code a palette.
- `bun run sync-docs` copies it into `static/` (generated, gitignored), along with the app's fonts from `src/lib/fonts/` into `static/fonts/` — the guide keeps no font files of its own. Preview from `static/`; opened straight from `docs/user-guide/` it falls back to the system font.
- Screenshots: `docs/user-guide/assets/**.png` are the captures, kept as PNG for the Microsoft Store listing and the landing page. The guides reference a lossy WebP copy (`<name>.webp`, committed next to each PNG) and only those referenced copies are synced into the app, since everything synced is embedded in the exe. The capture scripts refresh the copies automatically; after replacing a PNG by hand run `bun run guide-webp` (needs ImageMagick). `scripts/guide-assets.test.ts` fails if the embedded set exceeds its size budget (#1647).
- Guide image contract: `docs/user-guide/assets/manifest.json` defines every screenshot and expected pixel dimensions per language. `bun run sync-docs` and `src/lib/locales/guide-manifest.test.ts` validate complete parity between the guide HTML, manifest, and disk files (WebP and PNG masters) before build, failing on missing files or dimension mismatches. Run `bun scripts/guide-manifest.ts` to validate manually, or `bun scripts/guide-manifest.ts --generate` to update the manifest.

## Website

The same files are published as web pages at <https://esoltys.dev/luminous/guide/>. This repository is the only source: the site repository holds generated output, which is never edited there.

- `bun run guide:web` builds `guide-site/` (gitignored) and checks it: every language has the same pages, links, anchors and images resolve with exact case, no light screenshots, valid HTML. `scripts/guide-web.test.ts` runs the same checks in CI. To look at the result, serve `guide-site/` with any static server; its links are relative.
- One page per section at `<lang>/<section>/`, a contents page per language, and `<lang>/#<id>` redirects to the page holding that id. A section needs a sidebar link to get a page.
- Navigation comes from the guide's own sidebar and headings: the web sidebar (a menu at 900px and below; the contents page has none, as it lists the same sections), previous and next links in sidebar order, and an "On this page" list on sections with three or more `h2`/`h3` headings. Tech Info headings are never listed.
- Search runs in the browser over `<lang>/search.json`, built with the pages and fetched when the reader first uses search. `scripts/guide-web/search.js` owns the index format and the matching, including what it overlooks (accents on Latin letters, ё, Arabic harakat and letter variants).
- The words the website adds (labels, result counts) are in `scripts/guide-web/strings.ts`, in all 11 languages.
- The pages use `guide.css` and `guide.js` (lightbox only), plus `scripts/guide-web/site.css` for the landing page's colours, header, sidebar and search. They share the landing page's saved language and theme.
- `bun run guide:web:a11y` runs axe on a sample of the built pages in light and dark, at desktop and phone widths, with search and the phone menu open; CI runs it on frontend pull requests and before publishing. It needs `bunx playwright install chromium`. Everything but search and the theme button works without JavaScript.
- Only the dark screenshots are published, and they show in both themes.
- `.github/workflows/guide-publish.yml` publishes to `luminous/guide/` when a release is published, so the site matches the released app. Run it by hand (`workflow_dispatch`) to publish between releases; that publishes the branch you pick.
- The header says "Preview" until 2027.1.0 (`SHOW_PREVIEW_LABEL` in `scripts/guide-web/shell.ts`).
