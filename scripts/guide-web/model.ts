// Reads the 11 guide files once into one model of the guide: languages, sidebar
// groups, sections and their headings. Everything that builds website pages works
// from this model, so the guide HTML stays the only source.
//
// The languages must be structurally identical (same sections, groups and anchor
// ids). Anything else throws here, so no later step has to handle a missing page.
import * as fs from "node:fs";
import * as path from "node:path";
import { NodeType, parse, type HTMLElement, type Node } from "node-html-parser";

interface Heading {
  readonly id: string;
  readonly level: 2 | 3;
  readonly text: string;
  /** It heads a Tech Info sidebar rather than a stretch of the section. */
  readonly techInfo: boolean;
}

/** A stretch of a section's text under one listed heading. */
interface Part {
  /** The heading's id; empty for the text before the first one. */
  readonly id: string;
  readonly heading: string;
  readonly text: string;
}

export interface Section {
  readonly id: string;
  /** The section's own heading. */
  readonly title: string;
  /** Its sidebar icon, as inline SVG markup. */
  readonly icon: string;
  readonly headings: readonly Heading[];
  /** The headings a contents list shows: all but those of Tech Info sidebars. */
  readonly contents: readonly Heading[];
  /** The section's words, for search: its opening, then one part per listed heading. */
  readonly parts: readonly Part[];
  /** Every id inside the section, not counting the section's own. */
  readonly anchors: readonly string[];
  /** The section's markup as written in the guide: relative `assets/` images, `#id` links. */
  readonly html: string;
  /** Plain-text opening, for search results and link previews. */
  readonly description: string;
}

interface Group {
  readonly label: string;
  readonly sections: readonly Section[];
}

export interface LanguageGuide {
  /** Lowercase two-letter code; names the URL folder and the site's saved language. */
  readonly code: string;
  readonly htmlLang: string;
  readonly dir: "ltr" | "rtl";
  /** The guide's title, e.g. "Luminous User Guide". */
  readonly title: string;
  /** The words beside the wordmark, e.g. "User Guide". */
  readonly subtitle: string;
  readonly groups: readonly Group[];
  /** All sections in sidebar order. */
  readonly sections: readonly Section[];
}

const GUIDE_FILE = /^luminous-user-guide-([A-Z]{2})\.html$/;
const DESCRIPTION_LENGTH = 160;

function text(el: HTMLElement | null | undefined): string {
  return el?.textContent?.replace(/\s+/g, " ").trim() ?? "";
}

/** Elements whose words must not run into their neighbours'. */
const SEPARATE_TAGS = new Set(
  "aside br div figcaption figure h2 h3 kbd li ol p table td tr ul".split(" "),
);

/** The section's words, cut at its headings; a Tech Info sidebar stays with the
    text it follows. */
function partsOf(section: HTMLElement, headings: readonly Heading[]): Part[] {
  const parts = [{ id: "", heading: "", text: "" }];
  const byId = new Map(headings.map((h) => [h.id, h]));
  const walk = (node: Node) => {
    if (node.nodeType === NodeType.TEXT_NODE) parts.at(-1)!.text += node.textContent;
    if (node.nodeType !== NodeType.ELEMENT_NODE) return;
    const el = node as HTMLElement;
    const tag = el.rawTagName.toLowerCase();
    const heading = byId.get(el.id);
    if (heading) {
      // Every Tech Info sidebar is headed alike, so its heading is not indexed.
      if (!heading.techInfo) parts.push({ id: heading.id, heading: heading.text, text: "" });
      return;
    }
    // The title is indexed by itself.
    if (tag === "h1" || tag === "svg") return;
    const separate = SEPARATE_TAGS.has(tag);
    if (separate) parts.at(-1)!.text += " ";
    el.childNodes.forEach(walk);
    if (separate) parts.at(-1)!.text += " ";
  };
  section.childNodes.forEach(walk);
  return parts.map((p) => ({ ...p, text: p.text.replace(/\s+/g, " ").trim() }));
}

function describe(section: HTMLElement): string {
  const full = text(section.querySelector("p") ?? section.querySelector("li"));
  if (full.length <= DESCRIPTION_LENGTH) return full;
  const cut = full.slice(0, DESCRIPTION_LENGTH);
  const space = cut.lastIndexOf(" ");
  // Chinese has no spaces to break at; cut where the limit falls.
  return `${cut.slice(0, space > DESCRIPTION_LENGTH / 2 ? space : cut.length)}…`;
}

function readLanguage(file: string, code: string): LanguageGuide {
  const fail = (message: string): never => {
    throw new Error(`${path.basename(file)}: ${message}`);
  };
  const doc = parse(fs.readFileSync(file, "utf8"));
  const root = doc.querySelector("html")!;

  // A repeated id would leave a link to it with two places to go.
  const seen = new Set<string>();
  for (const { id } of doc.querySelectorAll("[id]")) {
    if (seen.has(id)) fail(`id "${id}" is used more than once`);
    seen.add(id);
  }

  const readSection = (id: string, icon: string): Section => {
    const el = doc.getElementById(id);
    if (!el?.hasAttribute("data-section")) return fail(`sidebar links to "#${id}", not a section`);
    const headings = [...el.querySelectorAll("h2, h3")].map((h): Heading => {
      if (!h.id) return fail(`heading "${text(h)}" needs an id (the same one in every language)`);
      const level = h.rawTagName.toLowerCase() === "h2" ? 2 : 3;
      const techInfo = h.parentNode?.classList.contains("tech-info") ?? false;
      return { id: h.id, level, text: text(h), techInfo };
    });
    if (headings[0]?.level === 3) fail(`"#${headings[0].id}" is an h3 with no h2 before it`);
    return {
      id,
      title: text(el.querySelector("h1")),
      icon,
      headings,
      contents: headings.filter((h) => !h.techInfo),
      parts: partsOf(el, headings),
      anchors: [...el.querySelectorAll("[id]")].map((e) => e.id),
      html: el.innerHTML,
      description: describe(el),
    };
  };

  const groups = [...doc.querySelectorAll(".sidebar .nav-group")].map((group): Group => ({
    label: text(group.previousElementSibling),
    sections: [...group.querySelectorAll("a")].map((a) =>
      readSection(a.getAttribute("href")!.slice(1), a.querySelector(".icon")?.innerHTML ?? ""),
    ),
  }));
  const sections = groups.flatMap((g) => g.sections);
  if (sections.length !== doc.querySelectorAll("[data-section]").length) {
    fail("every section must be linked from the sidebar exactly once");
  }

  return {
    code,
    htmlLang: root.getAttribute("lang") ?? code,
    dir: root.getAttribute("dir") === "rtl" ? "rtl" : "ltr",
    title: text(doc.querySelector("title")),
    subtitle: text(doc.querySelector(".brand .sub")),
    groups,
    sections,
  };
}

/** The guide's shape, which every language must share. */
function shape(guide: LanguageGuide): string {
  return guide.groups
    .map((g) =>
      g.sections
        .map((s) => [s.id, ...s.anchors, ...s.headings.map((h) => `h${h.level}:${h.id}`)].join(" "))
        .join("\n"),
    )
    .join("\n--\n");
}

/**
 * Codes of the guide languages still waiting to be translated from a revised
 * English guide (`localization-pending.json`). Such a language is left out of
 * the website build and not compared with English; its file is not edited. The
 * publish workflow refuses to run while any is listed.
 */
export function pendingLanguages(guideDir: string): string[] {
  const file = path.join(guideDir, "localization-pending.json");
  if (!fs.existsSync(file)) return [];
  const { languages } = JSON.parse(fs.readFileSync(file, "utf8")) as { languages: string[] };
  if (languages.includes("EN")) throw new Error("English cannot be pending localization");
  return languages.map((code) => code.toLowerCase());
}

/** Every language of the guide, English first. */
export function readGuide(guideDir: string): LanguageGuide[] {
  const pending = pendingLanguages(guideDir);
  const guides = fs
    .readdirSync(guideDir)
    .flatMap((file) => {
      const code = file.match(GUIDE_FILE)?.[1].toLowerCase();
      return code && !pending.includes(code) ? [readLanguage(path.join(guideDir, file), code)] : [];
    })
    .sort((a, b) => Number(b.code === "en") - Number(a.code === "en"));

  const [english, ...others] = guides;
  if (english?.code !== "en") throw new Error(`No English guide in ${guideDir}`);
  for (const guide of others) {
    if (shape(guide) !== shape(english)) {
      const expected = shape(english).split("\n");
      const actual = shape(guide).split("\n");
      const at = expected.findIndex((line, i) => line !== actual[i]);
      throw new Error(
        `The ${guide.code} guide's sections, ids or heading levels differ from English: expected "${expected[at]}", found "${actual[at]}"`,
      );
    }
  }
  return guides;
}
