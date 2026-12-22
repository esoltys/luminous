// Turns the guide model into the website: one page per section per language, a
// contents page per language, the language picker at the root and a sitemap, laid
// out as served under https://esoltys.dev/luminous/guide/. Links between pages are
// relative, so the output also works from any local server.
import * as fs from "node:fs";
import * as path from "node:path";
import { publishAssets } from "./assets";
import type { LanguageGuide, Section } from "./model";
import { BASE_URL, escapeHtml, pageDocument, rootDocument } from "./shell";
import { stringsFor } from "./strings";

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
  const html = section.html
    .trimEnd()
    .replace(/\shref="#([^"]*)"/g, (_, id) => ` href="${link(id)}"`)
    .replace(/\ssrc="assets\//g, ' src="../../assets/');
  return `  <a class="crumb" href="../">${stringsFor(guide.code).contents}</a>${html}`;
}

/** A language's contents page: every section, by sidebar group. */
function contentsContent(guide: LanguageGuide): string {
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
        pageDocument(guides, versions, { guide, rest, title, description, main, head }),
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
