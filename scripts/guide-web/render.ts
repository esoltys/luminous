// Turns the guide model into the website: one page per section per language, a
// contents page per language, the language picker at the root and a sitemap, laid
// out as served under https://esoltys.dev/luminous/guide/. Links between pages are
// relative, so the output also works from any local server.
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as path from "node:path";
import type { LanguageGuide, Section } from "./model";

export const BASE_URL = "https://esoltys.dev/luminous/guide/";

/** The guide may describe features not released yet. Set to false at 2027.1.0. */
const SHOW_PREVIEW_LABEL = true;

/** The words the website adds around the guide. */
interface Strings {
  /** The language's own name, for the language menu. */
  name: string;
  preview: string;
  contents: string;
  language: string;
  theme: string;
  skip: string;
}

const STRINGS: Record<string, Strings> = {
  en: {
    name: "English",
    preview: "Preview",
    contents: "Contents",
    language: "Language",
    theme: "Switch color theme",
    skip: "Skip to content",
  },
  fr: {
    name: "Français",
    preview: "Aperçu",
    contents: "Table des matières",
    language: "Langue",
    theme: "Changer de thème de couleurs",
    skip: "Passer au contenu",
  },
  de: {
    name: "Deutsch",
    preview: "Vorschau",
    contents: "Inhalt",
    language: "Sprache",
    theme: "Farbschema wechseln",
    skip: "Zum Inhalt springen",
  },
  es: {
    name: "Español",
    preview: "Vista previa",
    contents: "Contenido",
    language: "Idioma",
    theme: "Cambiar el tema de color",
    skip: "Saltar al contenido",
  },
  it: {
    name: "Italiano",
    preview: "Anteprima",
    contents: "Indice",
    language: "Lingua",
    theme: "Cambia tema colore",
    skip: "Vai al contenuto",
  },
  ru: {
    name: "Русский",
    preview: "Предпросмотр",
    contents: "Содержание",
    language: "Язык",
    theme: "Сменить цветовую тему",
    skip: "Перейти к содержимому",
  },
  uk: {
    name: "Українська",
    preview: "Попередній перегляд",
    contents: "Зміст",
    language: "Мова",
    theme: "Змінити колірну тему",
    skip: "Перейти до вмісту",
  },
  pt: {
    name: "Português",
    preview: "Prévia",
    contents: "Sumário",
    language: "Idioma",
    theme: "Alternar tema de cores",
    skip: "Pular para o conteúdo",
  },
  hi: {
    name: "हिन्दी",
    preview: "पूर्वावलोकन",
    contents: "विषय-सूची",
    language: "भाषा",
    theme: "रंग थीम बदलें",
    skip: "सामग्री पर जाएँ",
  },
  zh: {
    name: "简体中文",
    preview: "预览",
    contents: "目录",
    language: "语言",
    theme: "切换颜色主题",
    skip: "跳到正文",
  },
  ar: {
    name: "العربية",
    preview: "معاينة",
    contents: "المحتويات",
    language: "اللغة",
    theme: "تبديل سمة الألوان",
    skip: "تخطَّ إلى المحتوى",
  },
};

const HERE = import.meta.dirname;
const REPO_ROOT = path.resolve(HERE, "..", "..");
const FONT_DIRS = ["expose", "fira-sans"];

const escapeHtml = (value: string) =>
  value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const ICONS = {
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

export function renderSite(guides: LanguageGuide[], guideDir: string, outDir: string): void {
  const write = (to: string, content: string) => {
    const file = path.join(outDir, to);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content.replace(/[ \t]+$/gm, ""));
  };
  const copy = (from: string, to: string) => {
    fs.mkdirSync(path.dirname(path.join(outDir, to)), { recursive: true });
    fs.copyFileSync(from, path.join(outDir, to));
  };

  // Scripts, styles and what they load. The query string makes a changed file be
  // fetched again even though GitHub Pages lets browsers keep the old one.
  const versions = new Map<string, string>();
  for (const source of [
    path.join(guideDir, "guide.css"),
    path.join(guideDir, "guide.js"),
    path.join(HERE, "site.css"),
    path.join(HERE, "site.js"),
  ]) {
    const name = path.basename(source);
    copy(source, `static/${name}`);
    const content = fs.readFileSync(source, "utf8").replaceAll("\r\n", "\n");
    versions.set(name, createHash("sha256").update(content).digest("hex").slice(0, 8));
  }
  for (const name of ["luminous-mark.svg", "signature.svg"]) {
    copy(path.join(guideDir, name), `static/${name}`);
  }
  for (const dir of FONT_DIRS) {
    const fonts = path.join(REPO_ROOT, "src", "lib", "fonts", dir);
    for (const file of fs.readdirSync(fonts).filter((f) => f.endsWith(".woff2"))) {
      copy(path.join(fonts, file), `static/fonts/${file}`);
    }
  }

  // Only the dark captures the pages show are published; they serve both themes.
  const images = new Set<string>();
  for (const guide of guides) {
    for (const section of guide.sections) {
      for (const [, src] of section.html.matchAll(/\ssrc="(assets\/[^"]+)"/g)) images.add(src);
    }
  }
  for (const image of images) copy(path.join(guideDir, image), image);

  const codes = guides.map((g) => g.code);
  const sitemap: string[] = [""];

  /** The alternates of the page at `<lang>/<rest>`. */
  const alternates = (rest: string, fallback: string): Head["alternates"] => [
    ...guides.map((g): [string, string] => [g.htmlLang, `${g.code}/${rest}`]),
    ["x-default", fallback],
  ];

  const page = (
    guide: LanguageGuide,
    rest: string,
    head: Omit<Head, "url" | "alternates">,
    main: string,
    extra = "",
  ) => {
    const strings = STRINGS[guide.code];
    const url = `${guide.code}/${rest}`;
    const up = "../".repeat(url.split("/").length - 1);
    const asset = (name: string) => `${up}static/${name}?v=${versions.get(name)}`;
    const languages = guides
      .map((g) => {
        const current = g === guide ? ' aria-current="page"' : "";
        return `          <li><a href="${up}${g.code}/${rest}" data-lang="${g.code}" hreflang="${g.htmlLang}" lang="${g.htmlLang}"${current}>${STRINGS[g.code].name}</a></li>`;
      })
      .join("\n");
    const preview = SHOW_PREVIEW_LABEL
      ? `\n    <span class="preview">${strings.preview}</span>`
      : "";
    sitemap.push(url);
    write(
      `${url}index.html`,
      `<!DOCTYPE html>
<html lang="${guide.htmlLang}" dir="${guide.dir}" data-web>
<head>
${headTags({ ...head, url, alternates: alternates(rest, rest ? `en/${rest}` : "") })}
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
    <details class="lang-menu">
      <summary>${ICONS.globe}<span class="visually-hidden">${strings.language}: </span>${guide.code.toUpperCase()}</summary>
        <ul>
${languages}
        </ul>
    </details>
    <button type="button" class="theme-toggle" aria-label="${strings.theme}" hidden>${ICONS.moon}${ICONS.sun}</button>
  </div>
</header>
<main class="content" id="main">
${main}
</main>
</body>
</html>
`,
    );
  };

  for (const guide of guides) {
    const strings = STRINGS[guide.code];
    if (!strings) throw new Error(`No website strings for the "${guide.code}" guide`);
    const sectionOf = new Map(
      guide.sections.flatMap((s) => [s.id, ...s.anchors].map((id) => [id, s.id] as const)),
    );

    /** A `#id` link as written in `from`, pointed at the page that holds the id. */
    const link = (from: Section, id: string) => {
      const to = sectionOf.get(id);
      if (!to) throw new Error(`${guide.code}: section "${from.id}" links to unknown "#${id}"`);
      const hash = id === to ? "" : `#${id}`;
      return to === from.id ? hash || "./" : `../${to}/${hash}`;
    };

    for (const section of guide.sections) {
      const html = section.html
        .replace(/\shref="#([^"]*)"/g, (_, id) => ` href="${link(section, id)}"`)
        .replace(/\ssrc="assets\//g, ' src="../../assets/');
      page(
        guide,
        `${section.id}/`,
        { title: `${section.title} · ${guide.title}`, description: section.description },
        `  <a class="crumb" href="../">${strings.contents}</a>${html}`,
      );
    }

    const groups = guide.groups
      .map((group) => {
        const items = group.sections
          .map(
            (s) =>
              `      <li><a href="${s.id}/"><span class="icon">${s.icon}</span>${escapeHtml(s.title)}</a></li>`,
          )
          .join("\n");
        return `    <h2>${escapeHtml(group.label)}</h2>\n    <ul>\n${items}\n    </ul>`;
      })
      .join("\n");
    const anchors = Object.fromEntries(
      [...sectionOf].map(([id, to]) => [id, id === to ? `${to}/` : `${to}/#${id}`]),
    );
    page(
      guide,
      "",
      { title: guide.title, description: guide.sections[0].description },
      `  <div class="contents">\n    <h1>${escapeHtml(guide.title)}</h1>\n${groups}\n  </div>`,
      `\n  <script type="application/json" id="guide-anchors">${JSON.stringify(anchors)}</script>`,
    );
  }

  const english = guides[0];
  const links = guides
    .map(
      (g) =>
        `    <li><a href="${g.code}/" hreflang="${g.htmlLang}" lang="${g.htmlLang}">${STRINGS[g.code].name}</a></li>`,
    )
    .join("\n");
  write(
    "index.html",
    `<!DOCTYPE html>
<html lang="en">
<head>
${headTags({ title: english.title, description: english.sections[0].description, url: "", alternates: alternates("", "") })}
  <script>${pickLanguageScript(codes)}</script>
</head>
<body>
  <h1>${escapeHtml(english.title)}</h1>
  <ul>
${links}
  </ul>
</body>
</html>
`,
  );

  write(
    "sitemap.xml",
    `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${sitemap.map((url) => `  <url><loc>${BASE_URL}${url}</loc></url>`).join("\n")}
</urlset>
`,
  );
}
