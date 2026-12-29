# User Guide

Moved out of `AGENTS.md`; read this before editing the user guide.

- The user guide lives in `docs/user-guide/`: one `luminous-user-guide-{EN,FR,DE,ES,IT,RU,UK,PT,HI,ZH,AR}.html` per UI language plus shared `guide.css` / `guide.js`. It is plain HTML/CSS/JS maintained in this repo — edit it directly. It is published as web pages only: the app carries no copy, and its Help view and in-app links open the website in the app's language (#3087).
- Update every guide together in the same change, like locale strings.
- Every `h2` and `h3` has an `id`, the same in all 11 guides: it is the link to that heading on the website. Give a new heading a short English slug, and keep an existing one when rewording. The website build fails on a missing or mismatched id.
- Write it in the Luminous voice (`VOICE.md` in the `luminous-posts` repo): a friendly person helping you enjoy your own collection. Plain second person, invitational headings ("Bring in your collection", "Dress it up to match your mood"), no eyebrow label above a heading, no marketing intensifiers. UI labels, shortcuts and search syntax stay exact.
- Name controls by their on-screen label, never UI-designer terms such as "pill". Prefer a close crop of the relevant part of the window to a full-window screenshot.
- Use **add-on** (never **add-in**) for optional Microsoft Store items (themes, overlays, and the Visualizer engine), matching Microsoft Store / Partner Center terminology and the app UI. ("Add-in" is Microsoft's term for Microsoft 365 / Office extensions.)
- Structure: when adding or reorganizing a section, use the `esoltys-skills:diataxis-*` skills (`diataxis-audit` first for a reorganization). Keep each section to one form: a lesson, a task, a lookup, or an "About" discussion.
- Specs go in a "Tech Info" sidebar (`<aside class="tech-info">` after its text, both inside `<div class="with-tech">`), following "Tech Info sidebars" in `VOICE.md`. The main text never refers to one and reads complete without it.
- The published pages make no third-party requests: no CDN scripts or remote web fonts. Colours and fonts come from `scripts/guide-web/site.css`, so don't hard-code a palette.
- To preview, run `bun run guide:web` and serve `guide-site/`. The files under `docs/user-guide/` are sources, not finished pages.
- What makes a good screenshot (from the English revamp review):
  - Show the thing the text is about, not the whole window. Crop to the card, menu or panel being discussed, and open the state the text describes: a right-clicked column menu beats a bare table, and three open folder columns beat the Files landing page. Capture the cropped scenes at the same size as the others (settings cards are 800 px wide).
  - A crop must never include something unrelated, such as the player bar, another card or a half-cut row. Use a viewport tall enough to clear the player bar, and check the picture before using it.
  - Use Eric's real library, not mock data: it looks better and shows real covers and real names. Capture from a copy with scanning, watching and artwork writing off, never the real profile, and delete the copy afterwards. Machine names and folder paths are fine; keep passwords, tokens and sign-in codes out of every picture.
  - Show a setting in the state the text says is normal. A picture of "Off by default" with the switch on contradicts the sentence.
  - Place each picture right beside the paragraph or list it illustrates, and give it alt text that says what it shows and what state it is in.
  - Never show a defect. If a screenshot exposes a bug, file it, and patch the picture only if the fix is in review.
  - Order matches the app: shortcut tables, settings cards and sections follow the order the user meets them in.
- Screenshots: `docs/user-guide/assets/**.png` are the captures, kept as PNG (light and dark) for the Microsoft Store listing and the landing page. The guides reference a lossy WebP copy (`<name>.webp`, committed next to each PNG), and the website publishes the dark ones. The capture scripts refresh the copies automatically; after replacing a PNG by hand run `bun run guide-webp` (needs ImageMagick).
- Guide image contract: `docs/user-guide/assets/manifest.json` defines every screenshot and expected pixel dimensions per language. `bun run guide:web` and `src/lib/locales/guide-manifest.test.ts` validate complete parity between the guide HTML, manifest, and disk files (WebP and PNG masters), failing on missing files or dimension mismatches. Run `bun scripts/guide-manifest.ts` to validate manually, or `bun scripts/guide-manifest.ts --generate` to update the manifest.

## English first, then translations

When the English guide is restructured ahead of its translations, list the other languages in `docs/user-guide/localization-pending.json`. While a code is listed, the website build leaves that language out and does not compare its sections, ids or images with English, and its file is left untouched; the guide tests that read translated pages skip themselves. The publish workflow refuses to run while the list is not empty, because publishing would remove those languages from the website. When a language has been translated, remove its code, and it is checked and published like the others. The list is empty in normal times.

## Website

The same files are published as web pages at <https://esoltys.dev/luminous/guide/>. This repository is the only source: the site repository holds generated output, which is never edited there.

- `bun run guide:web` builds `guide-site/` (gitignored) and checks it: every language has the same pages, links, anchors and images resolve with exact case, no light screenshots, valid HTML. `scripts/guide-web.test.ts` runs the same checks in CI. To look at the result, serve `guide-site/` with any static server; its links are relative.
- One page per section at `<lang>/<section>/`, a contents page per language, and `<lang>/#<id>` redirects to the page holding that id. A section needs a sidebar link to get a page.
- Navigation comes from the guide's own sidebar and headings: the web sidebar (a menu at 900px and below; the contents page has none, as it lists the same sections), previous and next links in sidebar order, and an "On this page" list on sections with three or more `h2`/`h3` headings. Tech Info headings are never listed.
- Search runs in the browser over `<lang>/search.json`, built with the pages and fetched when the reader first uses search. `scripts/guide-web/search.js` owns the index format and the matching, including what it overlooks (accents on Latin letters, ё, Arabic harakat and letter variants).
- The words the website adds (labels, result counts) are in `scripts/guide-web/strings.ts`, in all 11 languages.
- The app links to a heading through `openGuide()` (`src/lib/utils/openGuide.ts`); `guideUrl.ts` beside it lists the ids it uses, and `guideUrl.test.ts` fails if a guide loses one.
- The pages use `guide.css` and `guide.js` (the screenshot lightbox), plus `scripts/guide-web/site.css` for the landing page's colours, header, sidebar and search. They share the landing page's saved language and theme.
- `bun run guide:web:a11y` runs axe on a sample of the built pages in light and dark, at desktop and phone widths, with search and the phone menu open; CI runs it on frontend pull requests and before publishing. It needs `bunx playwright install chromium`. Everything but search and the theme button works without JavaScript.
- Only the dark screenshots are published, and they show in both themes.
- `.github/workflows/guide-publish.yml` publishes to `luminous/guide/` when a release is published, so the site matches the released app. Run it by hand (`workflow_dispatch`) to publish between releases; that publishes the branch you pick.
- The header says "Preview" until 2027.1.0 (`SHOW_PREVIEW_LABEL` in `scripts/guide-web/shell.ts`).
