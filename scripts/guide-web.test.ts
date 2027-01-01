// @vitest-environment node
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { buildGuideSite, checkGuideSite } from "./guide-web.ts";
import { pendingLanguages } from "./guide-web/model.ts";
import { USER_GUIDE_DIR } from "./guide-assets.ts";
import { buildIndex, createSearch } from "./guide-web/search.js";

const LANGUAGES = ["ar", "de", "en", "es", "fr", "hi", "it", "pt", "ru", "uk", "zh"];

// Languages waiting for a translation of the revised English guide are not built (#3229).
const PENDING = pendingLanguages(USER_GUIDE_DIR);
const BUILT = LANGUAGES.filter((l) => !PENDING.includes(l));
const built = (...langs: string[]) => langs.every((l) => BUILT.includes(l));

let temp: string;
let site: string;

beforeAll(() => {
  temp = fs.mkdtempSync(path.join(os.tmpdir(), "guide-web-"));
  site = path.join(temp, "site");
  buildGuideSite(site);
}, 60_000);

afterAll(() => fs.rmSync(temp, { recursive: true, force: true }));

const read = (file: string, dir = site) => fs.readFileSync(path.join(dir, file), "utf8");

/** A throwaway copy of the guide sources with one file edited. */
function editedGuide(file: string, edit: (html: string) => string): string {
  const dir = fs.mkdtempSync(path.join(temp, "guide-"));
  for (const name of fs.readdirSync(USER_GUIDE_DIR)) {
    if (name.endsWith(".html") || name === "localization-pending.json") {
      fs.copyFileSync(path.join(USER_GUIDE_DIR, name), path.join(dir, name));
    }
  }
  fs.writeFileSync(path.join(dir, file), edit(read(file, dir)));
  return dir;
}

/**
 * A copy of the guide sources in which French is a copy of English, then edited, and no other
 * language is pending. Lets a test change one thing in a translation without depending on the
 * state of the real translations.
 */
function editedFrench(edit: (html: string) => string): string {
  const dir = editedGuide("luminous-user-guide-FR.html", () =>
    fs.readFileSync(path.join(USER_GUIDE_DIR, "luminous-user-guide-EN.html"), "utf8"),
  );
  const others = LANGUAGES.filter((l) => l !== "en" && l !== "fr").map((l) => l.toUpperCase());
  fs.writeFileSync(
    path.join(dir, "localization-pending.json"),
    JSON.stringify({ languages: others }),
  );
  const fr = path.join(dir, "luminous-user-guide-FR.html");
  fs.writeFileSync(fr, edit(fs.readFileSync(fr, "utf8")));
  return dir;
}

/**
 * A copy of the built site's English pages and everything they use, for tests that break one
 * page. Checking all languages again would only repeat the publish check, at ten times the cost.
 */
function englishSite(name: string): string {
  const copy = path.join(temp, name);
  fs.cpSync(site, copy, {
    recursive: true,
    filter: (source) => !BUILT.some((l) => l !== "en" && source === path.join(site, l)),
  });
  return copy;
}

describe("website user guide", () => {
  it("passes its own publish checks", async () => {
    expect(await checkGuideSite(site)).toEqual([]);
  }, 60_000);

  it("has every language, each with a page per section and the reporting page", () => {
    const dirs = fs.readdirSync(site).filter((d) => LANGUAGES.includes(d));
    expect(dirs.sort()).toEqual(BUILT);
    for (const lang of BUILT) {
      expect(read(`${lang}/reporting-a-problem/index.html`)).toContain(
        "https://github.com/esoltys/luminous/issues/new?template=bug_report.yml",
      );
    }
    if (built("ar")) {
      expect(read("ar/sources/index.html")).toContain('<html lang="ar" dir="rtl">');
    }
    if (built("pt")) {
      expect(read("pt/sources/index.html")).toContain('<html lang="pt-BR" dir="ltr">');
    }
  });

  it("sends <lang>/#<id> to the page holding the id", () => {
    const [, json] = read("en/index.html").match(/id="guide-anchors">([^<]*)</)!;
    const anchors = JSON.parse(json);
    expect(anchors.sources).toBe("sources");
    expect(anchors["own-artwork"]).toBe("sources");
  });

  it("points links between sections at their pages", () => {
    const pages = fs
      .readdirSync(path.join(site, "en"), { recursive: true, encoding: "utf8" })
      .filter((f) => f.endsWith(".html"))
      .map((f) => read(`en/${f.replaceAll("\\", "/")}`));
    expect(pages.some((html) => html.includes('href="../advanced-search/"'))).toBe(true);
  });

  it("marks the current section in the sidebar, which the contents page does without", () => {
    const current = (file: string) =>
      [...read(file).matchAll(/<a href="([^"]*)" aria-current="page"><span class="icon"/g)].map(
        (m) => m[1],
      );
    expect(current("en/sources/index.html")).toEqual(["../sources/"]);
    expect(read("en/index.html")).not.toContain("guide-nav");
  });

  it("lists a long section's headings, leaving out Tech Info", () => {
    const list = (file: string) =>
      read(file).match(/<nav class="on-this-page"[\s\S]*?<\/nav>/)?.[0];
    const addOns = list("en/add-ons/index.html")!;
    expect(addOns).toContain('<a href="#visualizer-engine">');
    expect(addOns).not.toContain("tech-info");
    const playback = list("en/now-playing/index.html")!;
    expect(playback).toContain('<a href="#visualizers">');
    expect(playback).not.toContain("tech-info");
    // Two headings are not enough for a list.
    expect(list("en/files/index.html")).toBeUndefined();
  });

  it("links the previous and next sections across groups", () => {
    const pager = (file: string) =>
      [...read(file).matchAll(/<a href="([^"]*)" rel="(prev|next)">/g)].map(
        (m) => `${m[2]} ${m[1]}`,
      );
    expect(pager("en/getting-started/index.html")).toEqual(["next ../add-ons/"]);
    // The last of "Everyday use" and the first of "How it works".
    expect(pager("en/lyrics/index.html")).toEqual(["prev ../share/", "next ../audio-pipeline/"]);
    expect(pager("en/reporting-a-problem/index.html")).toEqual([
      "prev ../add-ons/",
      "next ../collection/",
    ]);
    expect(pager("en/tips/index.html")).toEqual(["prev ../equalizer/"]);
  });

  it("reports a search result that leads nowhere", async () => {
    const copy = englishSite("stale-index");
    const index = JSON.parse(read("en/search.json", copy));
    index[0][2][1][0] = "gone";
    fs.writeFileSync(path.join(copy, "en", "search.json"), JSON.stringify(index));
    expect((await checkGuideSite(copy)).join("\n")).toContain("getting-started/#gone");
  }, 60_000);

  it("reports a missing image and a broken link", async () => {
    const copy = englishSite("broken");
    fs.rmSync(path.join(copy, "assets", "en-CA", "screenshots", "dark", "home-welcome.webp"));
    const page = "en/sources/index.html";
    fs.writeFileSync(
      path.join(copy, page),
      read(page, copy).replace('href="../"', 'href="../Nowhere/"'),
    );
    const problems = (await checkGuideSite(copy)).join("\n");
    expect(problems).toContain("home-welcome.webp");
    expect(problems).toContain("../Nowhere/");
  }, 60_000);

  it("keeps every table cell in its own element", () => {
    // A bare <code> or text node directly in a grid row becomes a grid item of its own, so a cell with
    // several extensions or the commas between them would land in other columns.
    // Translations still waiting for the revised English guide are fixed when they are translated.
    for (const lang of BUILT) {
      const name = `luminous-user-guide-${lang.toUpperCase()}.html`;
      const html = fs.readFileSync(path.join(USER_GUIDE_DIR, name), "utf8");
      expect(html.match(/<div class="tr[^"]*">\s*<(?!div)/g) ?? [], name).toEqual([]);
    }
  });

  it("refuses a guide whose languages differ", () => {
    const dir = editedFrench((html) => html.replace('id="own-artwork"', 'id="vos-images"'));
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/fr guide/);
  });

  it("refuses an id used twice", () => {
    const dir = editedGuide("luminous-user-guide-EN.html", (html) =>
      html.replace('id="metadata-enrichment"', 'id="own-artwork"'),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/"own-artwork"/);
  });

  it("refuses a heading at another level than in English", () => {
    const dir = editedFrench((html) =>
      html.replace(/<h3( id="own-artwork"[^>]*>.*?)<\/h3>/, "<h2$1</h2>"),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/heading levels/);
  });

  it("refuses a section whose headings skip a level", () => {
    const dir = editedGuide("luminous-user-guide-EN.html", (html) =>
      html.replace(/<h2( id="lyrics-tech-info">.*?)<\/h2>/, "<h3$1</h3>"),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/no h2 before it/);
  });

  it("refuses a heading without an id", () => {
    const dir = editedGuide("luminous-user-guide-EN.html", (html) =>
      html.replace(' id="own-artwork"', ""),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/needs an id/);
  });

  it("will not empty a folder it did not build", () => {
    const dir = fs.mkdtempSync(path.join(temp, "other-"));
    fs.writeFileSync(path.join(dir, "keep.txt"), "mine");
    expect(() => buildGuideSite(dir)).toThrow(/not overwriting/);
    expect(read("keep.txt", dir)).toBe("mine");
  });
});

describe("website user guide search", () => {
  const searchOf = (lang: string) => createSearch(JSON.parse(read(`${lang}/search.json`)));
  const urls = (lang: string, query: string) => searchOf(lang)(query).map((r) => r.url);

  /** One section with a heading and a body to search. */
  const searchText = (heading: string, text: string) =>
    createSearch(buildIndex([{ id: "s", title: "-", parts: [{ id: "h", heading, text }] }])) as (
      query: string,
    ) => { extract: string[] }[];

  // Needs the translations; runs again once they are no longer pending (#3229).
  it.skipIf(!built("zh", "hi", "ar", "ru"))(
    "finds a section of the built guide in Chinese, Hindi, Arabic and Russian",
    () => {
      // Inside a run of characters with no spaces.
      expect(urls("zh", "列表")[0]).toBe("playlists/");
      expect(urls("hi", "प्लेलिस्ट")).toContain("playlists/");
      // Typed with ha for ta marbuta, and without the article the guide writes.
      expect(urls("ar", "مكتبه")).toContain("collection/");
      expect(urls("ru", "ЭКВАЛАЙЗЕР")[0]).toBe("equalizer/");
    },
  );

  it.each([
    ["accents and case", "Égaliseur à l’écran", "ecran EGALI"],
    ["a decomposed accent", "Re\u0301sume\u0301", "resume"],
    ["ß and ligatures", "Straße, cœur", "strasse coeur"],
    ["ё", "Всё", "все"],
    ["harakat and alef forms", "إِعْدَادَات", "اعدادات"],
    ["alef maksura", "مستوى", "مستوي"],
    ["a preposition on the article", "بالمكتبة", "مكتبة"],
    ["a nukta", "फ़ाइल", "फाइल"],
    ["words without spaces", "打开设置页面", "设置"],
    ["Latin beside Chinese", "打开Luminous", "lumi"],
  ])("overlooks %s", (_, text, query) => {
    expect(searchText("", text)(query)).toHaveLength(1);
  });

  it("matches the beginnings of words only", () => {
    const search = searchText("", "Equalizer presets");
    expect(search("pre equa")).toHaveLength(1);
    expect(search("alizer")).toHaveLength(0);
    expect(search("equalizer radio")).toHaveLength(0);
    expect(search("  ")).toHaveLength(0);
  });

  it("keeps letters that their marks tell apart", () => {
    expect(searchText("", "мой")("мои")).toHaveLength(0);
    expect(searchText("", "गीत")("गत")).toHaveLength(0);
  });

  it("quotes whole letters around the match", () => {
    const [hindi] = searchText("", "सभी गानों को")("गान");
    expect(hindi.extract).toEqual(["सभी ", "गानों", " को"]);
    const [arabic] = searchText("", "في المَكْتَبَةِ الآن")("مكتبه");
    expect(arabic.extract[1]).toBe("مَكْتَبَةِ");
    const [french] = searchText("", "Un écran noir")("ecran");
    expect(french.extract).toEqual(["Un ", "écran", " noir"]);
  });

  it("ranks heading matches above matches in the text, then keeps the guide's order", () => {
    const search = createSearch(
      buildIndex([
        {
          id: "a",
          title: "Playback",
          parts: [{ id: "", heading: "", text: "Radio works too." }],
        },
        {
          id: "b",
          title: "Stations",
          parts: [
            { id: "", heading: "", text: "Listen live." },
            { id: "r", heading: "My radio", text: "Add your own." },
            { id: "s", heading: "Saved", text: "Radio favourites." },
          ],
        },
      ]),
    );
    expect(search("radio").map((r) => r.url)).toEqual(["b/#r", "a/", "b/#s"]);
  });
});
