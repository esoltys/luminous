// Turns the guide model into the website: one page per section per language, a
// contents page and a search index per language, the language picker at the root and a sitemap, laid
// out as served under https://esoltys.dev/luminous/guide/. Links between pages are
// relative, so the output also works from any local server.
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as path from "node:path";
import { publishAssets } from "./assets";
import type { LanguageGuide, Section } from "./model";
import { buildIndex } from "./search.js";
import { BASE_URL, escapeHtml, pageDocument, rootDocument, sectionIcon } from "./shell";
import { stringsFor } from "./strings";

/** A section is long enough for a list of its headings at this many. */
const LONG_SECTION_HEADINGS = 3;

/** The list of a long section's headings, h3 nested under the h2 before it. */
function onThisPage(guide: LanguageGuide, section: Section): string {
  if (section.contents.length < LONG_SECTION_HEADINGS) return "";
  const link = (h: Section["contents"][number]) => `<a href="#${h.id}">${escapeHtml(h.text)}</a>`;
  const items: { heading: Section["contents"][number]; under: Section["contents"][number][] }[] =
    [];
  for (const heading of section.contents) {
    const parent = items.at(-1);
    if (heading.level === 3 && parent?.heading.level === 2) parent.under.push(heading);
    else items.push({ heading, under: [] });
  }
  const list = items
    .map(({ heading, under }) => {
      const nested = under.length
        ? `<ul>${under.map((h) => `<li>${link(h)}</li>`).join("")}</ul>`
        : "";
      return `      <li>${link(heading)}${nested}</li>`;
    })
    .join("\n");
  return `
  <nav class="on-this-page" aria-labelledby="on-this-page">
    <p id="on-this-page">${stringsFor(guide.code).onThisPage}</p>
    <ul>
${list}
    </ul>
  </nav>`;
}

/**
 * A Tech Info heading ahead of the section's first h2 would skip a level after
 * the title; tell assistive technology it is at the second.
 */
function levelTechInfo(section: Section, html: string): string {
  const first = section.headings.findIndex((h) => h.level === 2);
  return section.headings
    .slice(0, first === -1 ? undefined : first)
    .filter((h) => !section.contents.includes(h))
    .reduce((out, h) => out.replace(`<h3 id="${h.id}"`, `$& aria-level="2"`), html);
}

/** Links to the sections before and after this one in sidebar order. */
function pager(guide: LanguageGuide, section: Section): string {
  const strings = stringsFor(guide.code);
  const at = guide.sections.indexOf(section);
  const link = (rel: "prev" | "next", to: Section | undefined) =>
    to
      ? `\n    <a href="../${to.id}/" rel="${rel}"><span class="pager__label">${rel === "prev" ? strings.previous : strings.next}</span><span class="pager__title">${escapeHtml(to.title)}</span></a>`
      : "";
  return `\n  <nav class="pager" aria-label="${strings.pager}">${link("prev", guide.sections[at - 1])}${link("next", guide.sections[at + 1])}
  </nav>`;
}

/** A section page's markup: the guide's own, with its links pointed at pages. */
function sectionContent(
  guide: LanguageGuide,
  section: Section,
  sectionOf: ReadonlyMap<string, string>,
): string {
  /** A `#id` link as written in the section, pointed at the page that holds the id. */
  const link = (id: string) => {
    const to = sectionOf.get(id);
    if (!to) throw new Error(`${guide.code}: section "${section.id}" links to unknown "#${id}"`);
    const hash = id === to ? "" : `#${id}`;
    return to === section.id ? hash || "./" : `../${to}/${hash}`;
  };
  const html = levelTechInfo(section, section.html)
    .trimEnd()
    .replace(/\shref="#([^"]*)"/g, (_, id) => ` href="${link(id)}"`)
    .replace(/\ssrc="assets\//g, ' src="../../assets/');
  // The list of headings belongs right under the title.
  return `  ${html.trimStart().replace("</h1>", () => `</h1>${onThisPage(guide, section)}`)}${pager(guide, section)}`;
}

/** A language's contents page: every section, by sidebar group. */
function contentsContent(guide: LanguageGuide): string {
  const groups = guide.groups
    .map((group) => {
      const items = group.sections
        .map((s) => `      <li><a href="${s.id}/">${sectionIcon(s)}${escapeHtml(s.title)}</a></li>`)
        .join("\n");
      return `    <h2>${escapeHtml(group.label)}</h2>\n    <ul>\n${items}\n    </ul>`;
    })
    .join("\n");
  return `  <div class="contents">\n    <h1>${escapeHtml(guide.title)}</h1>\n${groups}\n  </div>`;
}

/** Where `<lang>/#<id>` leads, read by site.js on the contents page. */
function anchorData(sectionOf: ReadonlyMap<string, string>): string {
  const anchors = Object.fromEntries(
    [...sectionOf].map(([id, to]) => [id, id === to ? `${to}/` : `${to}/#${id}`]),
  );
  return `\n  <script type="application/json" id="guide-anchors">${JSON.stringify(anchors)}</script>`;
}

export function renderSite(guides: LanguageGuide[], guideDir: string, outDir: string): void {
  const versions = publishAssets(guides, guideDir, outDir);
  const write = (to: string, content: string) => {
    const file = path.join(outDir, to);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, content);
  };
  const urls = [""];

  for (const guide of guides) {
    const sectionOf = new Map(
      guide.sections.flatMap((s) => [s.id, ...s.anchors].map((id) => [id, s.id] as const)),
    );
    const index = JSON.stringify(buildIndex(guide.sections));
    write(`${guide.code}/search.json`, index);
    const indexVersion = createHash("sha256").update(index).digest("hex").slice(0, 8);
    const writePage = (
      rest: string,
      title: string,
      description: string,
      main: string,
      head = "",
    ) => {
      urls.push(`${guide.code}/${rest}`);
      write(
        `${guide.code}/${rest}index.html`,
        pageDocument(guides, versions, {
          guide,
          rest,
          title,
          description,
          searchIndex: `${rest ? "../" : ""}search.json?v=${indexVersion}`,
          main,
          head,
        }),
      );
    };
    for (const section of guide.sections) {
      writePage(
        `${section.id}/`,
        `${section.title} · ${guide.title}`,
        section.description,
        sectionContent(guide, section, sectionOf),
      );
    }
    writePage(
      "",
      guide.title,
      guide.sections[0].description,
      contentsContent(guide),
      anchorData(sectionOf),
    );
  }

  write("index.html", rootDocument(guides));
  write(
    "sitemap.xml",
    `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls.map((url) => `  <url><loc>${BASE_URL}${url}</loc></url>`).join("\n")}
</urlset>
`,
  );
}
