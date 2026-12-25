// The HTML document around the pages: head, header, language menu, theme, search
// box, sidebar and the root's language picker. What goes inside a page is
// render.ts's business.
import { GUIDE_BASE_URL } from "../../src/lib/utils/guideUrl";
import { feedbackFormUrl } from "../../src/lib/utils/supportLinks";
import type { AssetVersions } from "./assets";
import type { LanguageGuide, Section } from "./model";
import { stringsFor } from "./strings";

export const BASE_URL = GUIDE_BASE_URL;

/** The guide may describe features not released yet. Set to false at 2027.1.0. */
const SHOW_PREVIEW_LABEL = true;

export const escapeHtml = (value: string) =>
  value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const ICONS = {
  menu: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 6h16M4 12h16M4 18h16"></path></svg>',
  globe:
    '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"></circle><path d="M2 12h20M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10Z"></path></svg>',
  moon: '<svg class="moon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z"></path></svg>',
  sun: '<svg class="sun" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"></circle><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"></path></svg>',
};

/** Applies a saved theme before first paint, as the landing page does. */
const THEME_SCRIPT = `try {
  const saved = localStorage.getItem("luminous-theme");
  if (saved === "light" || saved === "dark") document.documentElement.dataset.theme = saved;
} catch {}`;

/** Sends a reader of the root to their saved language, else their browser's. */
const pickLanguageScript = (codes: string[]) => `(function () {
  const codes = ${JSON.stringify(codes)};
  let saved = null;
  try {
    saved = localStorage.getItem("luminous-lang");
  } catch {}
  const browser = (navigator.languages || [navigator.language])
    .map((tag) => tag.slice(0, 2).toLowerCase())
    .find((code) => codes.includes(code));
  const lang = codes.includes(saved) ? saved : browser || "en";
  location.replace(lang + "/" + location.search + location.hash);
})();`;

interface Head {
  title: string;
  description: string;
  /** Path of this page below BASE_URL, ending in "/" (empty for the root). */
  url: string;
  /** The same page in each language, by hreflang tag, as paths below BASE_URL. */
  alternates: [hreflang: string, url: string][];
}

function headTags({ title, description, url, alternates }: Head): string {
  const meta = (attr: string, name: string, content: string) =>
    `  <meta ${attr}="${name}" content="${escapeHtml(content)}">`;
  return [
    '  <meta charset="utf-8">',
    '  <meta name="viewport" content="width=device-width, initial-scale=1">',
    `  <title>${escapeHtml(title)}</title>`,
    meta("name", "description", description),
    `  <link rel="canonical" href="${BASE_URL}${url}">`,
    ...alternates.map(
      ([lang, to]) => `  <link rel="alternate" hreflang="${lang}" href="${BASE_URL}${to}">`,
    ),
    meta("property", "og:type", "article"),
    meta("property", "og:site_name", "Eric James Soltys"),
    meta("property", "og:url", BASE_URL + url),
    meta("property", "og:title", title),
    meta("property", "og:description", description),
    meta("property", "og:image", "https://esoltys.dev/luminous/luminous-social.png"),
  ].join("\n");
}

/** The alternates of the page at `<lang>/<rest>`. */
function alternatesOf(
  guides: readonly LanguageGuide[],
  rest: string,
  fallback: string,
): Head["alternates"] {
  return [
    ...guides.map((g): [string, string] => [g.htmlLang, `${g.code}/${rest}`]),
    ["x-default", fallback],
  ];
}

export interface Page {
  guide: LanguageGuide;
  /** Path below the language folder, ending in "/" (empty for its contents page). */
  rest: string;
  title: string;
  description: string;
  /** The language's search index, relative to this page. */
  searchIndex: string;
  /** The markup inside <main>. */
  main: string;
  /** Extra markup for <head>. */
  head?: string;
}

/** A section's sidebar icon, which only decorates its title. */
export const sectionIcon = (section: Section) =>
  `<span class="icon" aria-hidden="true">${section.icon}</span>`;

/**
 * The guide's contents beside a section: a column on a wide window, and on a
 * narrow one a menu that the header's button opens without any script. The
 * contents page lists the same sections itself, so it has neither.
 */
function sidebar(guide: LanguageGuide, rest: string): string {
  const strings = stringsFor(guide.code);
  const current = (at: boolean) => (at ? ' aria-current="page"' : "");
  const groups = guide.groups
    .map((group, i) => {
      const items = group.sections
        .map(
          (s) =>
            `      <li><a href="../${s.id}/"${current(rest === `${s.id}/`)}>${sectionIcon(s)}${escapeHtml(s.title)}</a></li>`,
        )
        .join("\n");
      return `    <p class="nav-label" id="nav-group-${i}">${escapeHtml(group.label)}</p>
    <ul class="nav-group" aria-labelledby="nav-group-${i}">
${items}
    </ul>`;
    })
    .join("\n");
  return `  <nav class="sidebar" id="guide-nav" popover aria-label="${strings.contents}">
    <button type="button" class="nav-close" popovertarget="guide-nav" popovertargetaction="hide">${strings.close}</button>
    <ul class="nav-group">
      <li><a href="../">${strings.contents}</a></li>
    </ul>
${groups}
  </nav>`;
}

/** The search box, shown once site.js can run it; search.js does the rest. */
function searchBox(guide: LanguageGuide, module: string, index: string): string {
  const { search, results, noResults, searchUnavailable } = stringsFor(guide.code);
  const messages = { results, noResults, unavailable: searchUnavailable };
  return `<search class="guide-search" data-module="${module}" data-index="${index}" data-messages="${escapeHtml(JSON.stringify(messages))}" hidden>
      <label class="visually-hidden" for="guide-search-input">${search}</label>
      <input type="search" id="guide-search-input" placeholder="${search}" autocomplete="off" spellcheck="false">
      <div class="guide-search__panel">
        <p role="status"></p>
        <ul aria-label="${search}"></ul>
      </div>
    </search>`;
}

/** One page of a language, as a whole document. */
export function pageDocument(
  guides: readonly LanguageGuide[],
  versions: AssetVersions,
  { guide, rest, title, description, searchIndex, main, head: extra = "" }: Page,
): string {
  const strings = stringsFor(guide.code);
  const url = `${guide.code}/${rest}`;
  const up = "../".repeat(url.split("/").length - 1);
  const asset = (name: string) => `${up}static/${name}?v=${versions.get(name)}`;
  const languages = guides
    .map((g) => {
      const current = g === guide ? ' aria-current="page"' : "";
      return `          <li><a href="${up}${g.code}/${rest}" data-lang="${g.code}" hreflang="${g.htmlLang}" lang="${g.htmlLang}"${current}>${stringsFor(g.code).name}</a></li>`;
    })
    .join("\n");
  const navToggle = rest
    ? `    <button type="button" class="nav-toggle" popovertarget="guide-nav">${ICONS.menu}${strings.contents}</button>\n`
    : "";
  const nav = rest ? `${sidebar(guide, rest)}\n` : "";
  const preview = SHOW_PREVIEW_LABEL ? `\n    <span class="preview">${strings.preview}</span>` : "";
  return `<!DOCTYPE html>
<html lang="${guide.htmlLang}" dir="${guide.dir}">
<head>
${headTags({ title, description, url, alternates: alternatesOf(guides, rest, rest ? `en/${rest}` : "") })}
  <meta name="color-scheme" content="light dark">
  <link rel="icon" type="image/svg+xml" href="${up}static/luminous-mark.svg">
  <script>${THEME_SCRIPT}</script>
  <link rel="stylesheet" href="${asset("guide.css")}">
  <link rel="stylesheet" href="${asset("site.css")}">
  <script src="${asset("guide.js")}"></script>
  <script defer src="${asset("site.js")}"></script>${extra}
</head>
<body>
<a class="skip-link" href="#main">${strings.skip}</a>
<header class="site-header">
  <div class="brand">
    <a class="site-header__home" href="/luminous/"><img src="${up}static/luminous-mark.svg" alt="" width="28" height="28"><span class="wordmark">Luminous</span></a>
    <a class="sub" href="${up}${guide.code}/">${escapeHtml(guide.subtitle)}</a>${preview}
  </div>
  <div class="site-header__actions">
${navToggle}    <details class="lang-menu">
      <summary>${ICONS.globe}<span class="visually-hidden">${strings.language}: </span>${guide.code.toUpperCase()}</summary>
        <ul>
${languages}
        </ul>
    </details>
    <button type="button" class="theme-toggle" aria-label="${strings.theme}" hidden>${ICONS.moon}${ICONS.sun}</button>
    ${searchBox(guide, asset("search.js"), searchIndex)}
  </div>
</header>
<div class="layout">
${nav}  <main class="content" id="main" tabindex="-1">
${main}
  </main>
</div>
<footer class="guide-footer">
  <a href="${escapeHtml(feedbackFormUrl("User guide"))}">${strings.contact}</a>
</footer>
</body>
</html>
`;
}

/** The guide's root: picks the reader's language, or lists them all. */
export function rootDocument(guides: readonly LanguageGuide[]): string {
  const codes = guides.map((g) => g.code);
  const english = guides[0];
  const links = guides
    .map(
      (g) =>
        `    <li><a href="${g.code}/" hreflang="${g.htmlLang}" lang="${g.htmlLang}">${stringsFor(g.code).name}</a></li>`,
    )
    .join("\n");
  return `<!DOCTYPE html>
<html lang="en">
<head>
${headTags({ title: english.title, description: english.sections[0].description, url: "", alternates: alternatesOf(guides, "", "") })}
  <script>${pickLanguageScript(codes)}</script>
</head>
<body>
  <h1>${escapeHtml(english.title)}</h1>
  <ul>
${links}
  </ul>
</body>
</html>
`;
}
