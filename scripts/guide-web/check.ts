// Checks a built website guide the way a visitor and a crawler meet it. It reads
// only the output folder, so it vouches for what is about to be published:
// nothing here goes through the site repository's pull request checks.
import * as fs from "node:fs";
import * as path from "node:path";
import { HtmlValidate } from "html-validate";
import { parse } from "node-html-parser";
import type { Index } from "./search.js";
import { BASE_URL } from "./shell";

/** The same rules the site repository runs, less those the guide's markup is not written for. */
const HTML_RULES = {
  extends: ["html-validate:recommended"],
  rules: {
    "void-style": "off" as const,
    // Tables in the guide set their column widths with a custom property.
    "no-inline-style": ["error" as const, { allowedProperties: ["--cols"] }],
  },
};

/** The guide's path on the site. */
const GUIDE_PATH = new URL(BASE_URL).pathname;
/** The one page on the site, outside the guide, that the pages link to. */
const SITE_LINKS = new Set(["/luminous/"]);
/** Folders of the output that hold files rather than a language. */
const FILE_DIRS = new Set(["static", "assets"]);

/** Every file below `dir`, as `/`-separated paths with the names' stored case. */
function listFiles(dir: string, prefix = ""): string[] {
  return fs.readdirSync(path.join(dir, prefix), { withFileTypes: true }).flatMap((entry) => {
    const name = prefix ? `${prefix}/${entry.name}` : entry.name;
    return entry.isDirectory() ? listFiles(dir, name) : [name];
  });
}

/** Problems found in the website guide built in `outDir`; empty when it can be published. */
export async function checkGuideSite(outDir: string): Promise<string[]> {
  const problems: string[] = [];
  // Matching names from this set is case-exact everywhere, like GitHub Pages.
  const files = new Set(listFiles(outDir));
  const read = (file: string) => fs.readFileSync(path.join(outDir, file), "utf8");
  const pages = [...files].filter((f) => f.endsWith("index.html")).sort();

  const documents = new Map(pages.map((p) => [p, parse(read(p))]));
  const used = new Set<string>();

  /** Resolves a URL written in `from`; reports it unless it leads somewhere real. */
  const follow = (from: string, url: string) => {
    if (SITE_LINKS.has(url)) return;
    const resolved = new URL(url, BASE_URL + from);
    if (!/^https?:$/.test(resolved.protocol)) {
      problems.push(`${from}: "${url}" only works inside the app`);
      return;
    }
    // Another site's page, written in full.
    if (/^https?:/.test(url) && !url.startsWith(BASE_URL)) return;
    if (!resolved.pathname.startsWith(GUIDE_PATH)) {
      problems.push(`${from}: "${url}" leaves the guide`);
      return;
    }
    let file = decodeURIComponent(resolved.pathname.slice(GUIDE_PATH.length));
    if (file === "" || file.endsWith("/")) file += "index.html";
    if (!files.has(file)) {
      problems.push(`${from}: "${url}" points at no file (names are case-sensitive)`);
      return;
    }
    used.add(file);
    const id = decodeURIComponent(resolved.hash.slice(1));
    if (id && !documents.get(file)?.getElementById(id)) {
      problems.push(`${from}: "${url}" points at a missing anchor`);
    }
  };

  const checkedIndexes = new Set<string>();
  /** The search box's files, and that every result it can give leads somewhere. */
  const followSearch = (page: string) => {
    const box = documents.get(page)!.querySelector(".guide-search");
    if (!box) return;
    follow(page, box.getAttribute("data-module")!);
    const url = box.getAttribute("data-index")!;
    follow(page, url);
    const file = new URL(url, BASE_URL + page).pathname.slice(GUIDE_PATH.length);
    if (!files.has(file) || checkedIndexes.has(file)) return;
    checkedIndexes.add(file);
    for (const [id, , parts] of JSON.parse(read(file)) as Index) {
      for (const [anchor] of parts) follow(file, anchor ? `${id}/#${anchor}` : `${id}/`);
    }
  };

  const validator = new HtmlValidate(HTML_RULES);
  for (const [page, doc] of documents) {
    const report = await validator.validateString(read(page), path.join(outDir, page));
    for (const message of report.results.flatMap((r) => r.messages)) {
      problems.push(`${page}:${message.line}: ${message.message} (${message.ruleId})`);
    }
    for (const el of doc.querySelectorAll("[href], [src]")) {
      follow(page, el.getAttribute("href") ?? el.getAttribute("src")!);
    }
    const anchors = doc.getElementById("guide-anchors");
    if (anchors) {
      const sections: Record<string, string> = JSON.parse(anchors.textContent!);
      for (const [id, section] of Object.entries(sections)) {
        follow(page, id === section ? `${section}/` : `${section}/#${id}`);
      }
    }
    followSearch(page);
  }
  for (const css of [...files].filter((f) => f.endsWith(".css"))) {
    for (const [, url] of read(css).matchAll(/url\(\s*['"]?([^'")]+)['"]?\s*\)/g)) {
      if (!url.startsWith("data:")) follow(css, url);
    }
  }

  // Every language has the same pages.
  const languages = new Map<string, string[]>();
  for (const page of pages) {
    const [code, ...rest] = page.split("/");
    if (!rest.length || FILE_DIRS.has(code)) continue;
    languages.set(code, [...(languages.get(code) ?? []), rest.join("/")]);
  }
  const english = languages.get("en") ?? [];
  for (const [code, own] of languages) {
    for (const missing of english.filter((p) => !own.includes(p))) {
      problems.push(`${code}: no page for ${missing}`);
    }
    for (const extra of own.filter((p) => !english.includes(p))) {
      problems.push(`${code}: ${extra} has no English page`);
    }
  }

  for (const file of files) {
    if (file.includes("/light/")) problems.push(`${file}: light screenshots are not published`);
    if (file.startsWith("assets/") && !used.has(file)) problems.push(`${file}: no page shows it`);
  }

  const listed = new Set(
    [...read("sitemap.xml").matchAll(/<loc>([^<]*)<\/loc>/g)].map((m) => m[1]),
  );
  for (const page of pages) {
    const url = BASE_URL + page.slice(0, -"index.html".length);
    if (!listed.delete(url)) problems.push(`sitemap.xml: ${url} is missing`);
  }
  for (const url of listed) problems.push(`sitemap.xml: ${url} is not a page`);

  return problems;
}
