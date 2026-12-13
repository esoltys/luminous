# UI/UX Design Conventions

Moved out of `AGENTS.md`; read this before any UI, animation, copy or locale change.

- **Responsive breakpoints: viewport for the shell, container for what lives inside it.** Window-size
  tiers are declared once as `breakpoint.*` design tokens in `src/lib/tokens/luminous.tokens.json` (generating `--breakpoint-*`) and mirrored by `BREAKPOINT_*_PX` in
  `src/lib/constants.ts` (`breakpoints.test.ts` fails if they drift): `xs` 420, `sm` 640 (compact to medium),
  `md` 768 (right panel), `lg` 1024 (sidebar). Height tiers are `HEIGHT_BREAKPOINT_*_PX` (JS-only, 160/600, plus 760 for the playlist views' pinned headers).
  Use them for app-shell decisions only. Anything that depends on the space a component actually gets (it
  moves with the sidebar and right panel) uses a container query with Tailwind's named sizes (`@sm`, `@3xl`),
  never a viewport prefix or an arbitrary `min-[Npx]` / `@min-[Npx]` value. Structural show/hide goes through
  `windowLayoutStore`; pure styling goes through CSS. Never both for one decision.

- **Shared primitives before raw elements**: controls go through the primitives in `src/lib/components/`:
  `Button` for text buttons, `IconActionButton` for icon-only ones, `LinkButton` for inline text actions,
  `Toggle`, `SegmentedToggle`, `HeartToggle`, `Checkbox`, `RadioGroup`, `Input`, `Select`, `Listbox`, `ChipInput` / `PlainChipInput`,
  `TickedRangeSlider` and `FormField` for forms, `Modal` / `ConfirmDialog` for modal dialogs, and
  `ContextMenu` with `ContextMenuItem` / `ContextMenuDivider` / `ContextMenuSubmenu` for menus. When none
  fits, add the variant or prop to the primitive and its Storybook story; a local copy of a primitive's
  class string is the smell. A raw `<button>` or `<input>` is right only for a real one-off: a card, row or
  tile that is itself the hit area, a canvas-like control (heatmap cell, scrubber, resize handle, colour
  swatch), or the element inside a primitive. Audit and follow-ups: #2610.

- **Toast persistence**: Toasts must never auto-dismiss unless an explicit `durationMs` is passed by the
  caller. By default, toasts stay visible until the user clicks the `X` button. The user can override
  this per notification type (Settings → General → Notifications, or a toast's `⋯` menu): off, high
  priority (always stays) or low priority (always auto-dismisses). `toastStore` applies the preference,
  so callers never read it; a source that notifies on its own raises toasts through
  `toastStore.channel(type)`, and plain `toastStore.show()` is an "Action confirmation". Errors and
  warnings ignore the preference. Library, device and playback notifications can also wait to be
  grouped (#2424): a source that repeats a countable event calls `channel.report(kind, count)` rather
  than building its own debounce, and the store sums each kind into one toast.

- **Explicit-action-only celebrations**: Micro-animations (heart pulse, confetti, etc.) must fire only in
  response to a deliberate user interaction (e.g., a click handler). Never trigger them from a reactive
  `$effect` or a prop-change watcher — doing so causes false positives when the song changes and a
  different (already-favourited) song loads. Enforced by `celebration-in-effect`.

- **Motion budget**: every animation must name its purpose — feedback, spatial continuity, state
  legibility, bridging a jarring change, first-run explanation, or rare delight. If it has none,
  don't build it.
  - **Frequency decides whether it animates.** 100+/day (seek, volume drag, scroll, column resize,
    row selection): none. Tens/day (panel toggle, view switch): near-imperceptible. Occasional
    (dialogs, theme switch): standard. Rare/first-run (welcome, celebrations): the only place for delight.
  - **Keyboard shortcuts snap.** The key asks for the result, not the journey — wrap layout changes
    triggered from a hotkey in `instantly()` in `+layout.svelte`.
  - **Durations**: press/toggle 100–160 ms, tooltip/popover 125–200 ms, menu/list 150–250 ms,
    panel/drawer/dialog 200–300 ms. Nothing ordinary exceeds 300 ms; only rare-tier
    `animations.css` celebrations may.
  - **Easing**: ease-out for entrances *and* exits (`cubicOut` on `out:` too — Svelte eases the
    outro's progress, so `cubicIn` there is an ease-in exit), ease-in-out for movement, `ease` for
    hover/colour. Never ease-in.
  - **Retriggerable effects use CSS transitions, not keyframes**, so a re-trigger continues from
    where the element is instead of restarting.
  - **Visualisers are signal.** Decorative chrome must never pulse, breathe or drift in a way that
    could be mistaken for the spectrum or waveform.

- **Accessibility: WCAG 2.2 AA**, applied to the app through WCAG2ICT. `bun run test:a11y` runs axe
  on every Storybook story under System light and dark, plus System dark with motion on, and CI fails
  on any new violation; `bun run test:a11y:all-themes` covers every theme, and `bun run report:a11y`
  builds the static report published on every push to `main` at
  [esoltys.dev/luminous/accessibility/](https://esoltys.dev/luminous/accessibility/) (#2643). The runs use Chromium,
  which stands in for WebView2 but not for WKWebView or WebKitGTK.
  - A story that breaks a rule turns it off with `a11yWaivers()` (`src/lib/testing/a11yWaivers.ts`),
    naming the issue that fixes it or the reason it stays.
  - A `svelte-ignore a11y_*` carries the same note after its codes (`— fix in #NNNN`), enforced by
    `bun run lint:a11y-ignores`.
  - Icons are decorative by default (`IconDefaults.svelte`): name the control, not the icon.
  - Checked by hand only: what a screen reader announces, focus order and where focus lands after
    views and dialogs change, and everything outside the webview (title bar, tray icon, native
    menus).
  - Reduced motion is part of the target (below). (#2611)

- **Reduced motion**: import `fly`/`slide`/`scale`/`fade` from `src/lib/utils/motion.ts`, never from
  `svelte/transition` — the wrappers drop transforms (and make `slide` instant) under
  `prefers-reduced-motion`, which CSS can't do for JS transitions. CSS transitions are covered by the
  `!important` reduce block at the end of `animations.css`. Reduced means fewer and gentler, never zero: keep opacity/colour.

- **No hover-only information**: a native `title=` is fine when it repeats something already visible
  (a button's own text/`aria-label`, truncated text whose full value is shown elsewhere). When the hint
  is the only place that information appears, use `HelpTip.svelte` (focusable, opens on hover *and*
  keyboard focus, closes on Escape/press/wheel, read as a description) or show the text inline — a
  `title` on a non-focusable element never appears for keyboard users.

- **State is never colour-only**: warnings, errors, status and destructive actions use
  `text-brand-text-primary`/`-secondary` (never `text-red-*`, `bg-amber-*`, `border-emerald-*` and the
  like — a theme can share that colour, and palette values ignore the theme's contrast) and say what
  they mean with an icon, wording, a sign or a shape change (filled vs hollow). Enforced by
  `bun run lint:state-colours`, with no allowlist (#1878).

- **Readable text has no alpha**: artist names, counts, timestamps, labels and body copy use
  `text-brand-text-primary` or `text-brand-text-secondary` at full strength, never `text-brand-text-secondary/70`
  or an `opacity-*` on the text. The themes guarantee 4.5:1 for those two colours only; `/70` of secondary is
  2.9:1 on Luminous light. Show hierarchy with size, weight or the primary-vs-secondary choice, and a resting
  secondary / hover primary pair for controls. Enforced by `bun run lint:text-alpha` (#2344); the only
  exemptions are `disabled:` variants and the synced-lyrics fade in `src/lib/utils/lyricsStyle.ts`.

- **Colours come from the design tokens**: `src/lib/tokens/luminous.tokens.json` (W3C DTCG) defines each
  brand colour's role and contract and generates `src/lib/styles/tokens.css` (`bun run tokens:generate`;
  never edit the output). Storybook's Foundations/Tokens page shows them live. A hex literal in a component
  fails `bun run lint:hex-colours` unless its allowlist names the file, colour and reason (#2609).

- **The end of playback is not a celebration**: running out of music raises no toast and no
  celebration animation (#2599). The miniplayer and Immersive Session Wrap cards name what finished
  (e.g., "Jazz Classics Complete"), not generic text. The `playerStore.activeContextName` field
  carries this name; auto-playlists (Favourites, Recently Added, etc.) must pass their `displayName` to
  `playerStore.playSongs()` so the context propagates correctly.

- **The UI never re-derives a law the backend owns**: show the backend's own value or call its
  accessor — never reimplement its formula in a component. A copy drifts, and is usually right only
  at the endpoints nobody spot-checks (e.g. the EQ curve drew shelf bands as bells, #1248). Slider
  bounds are part of the law: read them from the backend rather than retyping them.

- **A cached verdict is shown only next to what it answered**: if a control's label or enabled state
  depends on an expensive check, key the result on its inputs, re-check the key on each read, and
  show "stale" or disable the control when it no longer matches.

- **`<select>`: assignment or reload?** Re-picking the selected option fires no `change`. If picking
  re-applies something, give a second path — a reload button, or a "Custom" state that makes
  re-picking a real change (as the EQ preset picker does).

- **No hand-typed versions, counts or dates in the UI**: derive them from one constant or the build.

- **Sentence-case labels, no tracked uppercase**: labels, headings and column headers are sentence case in
  every locale, including the English source string ("Sample rate", not "Sample Rate"). Auto-playlist,
  mix, and population-mode suffix titles are the exception and use Title Case in English ("Daily Mix 1",
  "On Repeat", "Deep Cuts", "Morning Mix") so they match Title Case library metadata. Hierarchy comes from
  size, weight and colour via `label-field` (form labels), `label-heading` (section and column headers) and
  `label-small` (chips, captions) in `src/app.css`, which set size and weight; add the colour at the call
  site. Never use `uppercase` or `tracking-wide*`. Codes and abbreviations that are data rather than labels
  (hex values, language codes, file types) use `code-caps`. Enforced by `no-uppercase-label`.

- **Ellipsis on modal and picker triggers**: text buttons (`Button`, `LinkButton`, raw `<button>`) and menu
  items (`ContextMenuItem`, native menu items) that open a modal (`<Modal>`), confirmation dialog
  (`<ConfirmDialog>`), or OS file/folder picker (`open()` / `save()`) end with the Unicode ellipsis
  character (`…`, U+2026) — e.g. `"Open…"`, `"New Playlist…"`, `"Share Card…"`. Never use three ASCII
  periods (`...`), and never put `…` in a shared locale key used as a modal title, confirm button inside
  the dialog, or icon-only tooltip (split a dedicated trigger key instead). Omit `…` on icon-only buttons,
  `<Popover>` triggers, `<ContextMenuSubmenu>` items, view/tab navigation, and immediate actions without a
  dialog.

- **A disabled or inert control is a defect**: don't ship a control whose value nothing consumes.

- **Icon semantics**: Avoid icons that imply system-level tracking or achievement recording (e.g.,
  `<Trophy>`). For milestone/completion moments, prefer neutral icons like `<Star>` that convey
  "special" without implying a leaderboard or achievement system.

- **"Song" is the user-facing noun**: UI copy, locale strings and the user guide say "song". Keep
  "track" for the audio/metadata senses (track number, CUE track) and for identifiers and MCP tool
  names, which are external contracts.

- **Instructive, not descriptive, copy voice**: Hint/help text under a toggle, button, or tab should
  tell the user what to do or what happens when they act ("Scan watched folders for new files"), not
  describe the feature in third person ("Scans watched folders for new files") or lead with an adverb
  ("Automatically scans..."). Match the imperative voice of the control's own label. This applies to
  `src/lib/locales/en.ts` hint/tooltip strings specifically — section headings and status/value labels
  are fine as descriptive text.

- **i18n is not optional**: every new user-facing string key added to `src/lib/locales/en.ts` must be
  added to every other base locale file in `src/lib/locales/` (`ar`, `de`, `es`, `fr`, `hi`, `it`,
  `pt-BR`, `ru`, `uk`, `zh-Hans`; list the directory, since the set grows), including the full-file
  `fr-FR`, with an actual translation,
  not a copy of the English text, in the same change. The partial `en-US` / `en-GB` variants fall back
  to their base and only carry keys that differ. `i18n.t()` falls back to English when a key is missing,
  but this is strictly a runtime fallback for safety — never a substitute for translating. Completeness
  (no missing keys, no stale keys), placeholder token matching, and non-identical translations (unless
  explicitly allowlisted in `IDENTICAL_OK`) are enforced in CI by `src/lib/locales/locales.test.ts`.

- **Translation guidelines**: adding a locale, per-language terminology authorities, register and
  placeholder/`{count}` conventions live in [docs/TRANSLATIONS.md](TRANSLATIONS.md).

- **French is Canadian French**: for `src/lib/locales/fr.ts` and the French user guide, check terms in
  the OQLF's Grand dictionnaire terminologique (vitrinelinguistique.oqlf.gouv.qc.ca) first, then
  TERMIUM Plus. Established terms: *étiquette* (tag), *diffusion en continu* (streaming), *bogue*
  (bug), *liste de lecture* (playlist), *simple* (single), *zone de notification* (system tray),
  *palmarès* (chart), *image dans l'image* (picture-in-picture). Typography: a space before `:` and
  inside « », none before `?`, `!` or `;`.

- **Bidi truncation on user/library metadata**: inline truncated elements (`truncate`) displaying
  user-supplied or library metadata (song titles, artist/album/playlist names, tags, genres) must set
  `dir="auto"` so `text-overflow: ellipsis` clips the trailing end of the text's own script (right
  for LTR, left for RTL) even when the app UI is in an RTL locale. `src/app.css` pairs
  `[dir="auto"].truncate` with `text-align: match-parent` (unless explicitly aligned with
  `text-center`/`text-end`/`text-left`/`text-right`) so items remain anchored to the parent
  container's start edge.
