// @vitest-environment node
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { buildGuideSite, checkGuideSite } from "./guide-web.ts";
import { USER_GUIDE_DIR } from "./guide-assets.ts";

const LANGUAGES = ["ar", "de", "en", "es", "fr", "hi", "it", "pt", "ru", "uk", "zh"];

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
    if (name.endsWith(".html")) {
      fs.copyFileSync(path.join(USER_GUIDE_DIR, name), path.join(dir, name));
    }
  }
  fs.writeFileSync(path.join(dir, file), edit(read(file, dir)));
  return dir;
}

describe("website user guide", () => {
  it("passes its own publish checks", async () => {
    expect(await checkGuideSite(site)).toEqual([]);
  }, 60_000);

  it("has every language, each with a page per section and the reporting page", () => {
    const dirs = fs.readdirSync(site).filter((d) => LANGUAGES.includes(d));
    expect(dirs.sort()).toEqual(LANGUAGES);
    for (const lang of LANGUAGES) {
      expect(read(`${lang}/reporting-a-problem/index.html`)).toContain(
        "https://github.com/esoltys/luminous/issues/new?template=bug_report.yml",
      );
    }
    expect(read("ar/sources/index.html")).toContain('<html lang="ar" dir="rtl" data-web>');
    expect(read("pt/sources/index.html")).toContain('<html lang="pt-BR" dir="ltr" data-web>');
  });

  it("sends <lang>/#<id> to the page holding the id", () => {
    const [, json] = read("de/index.html").match(/id="guide-anchors">([^<]*)</)!;
    const anchors = JSON.parse(json);
    expect(anchors.sources).toBe("sources/");
    expect(anchors["own-artwork"]).toBe("sources/#own-artwork");
  });

  it("points links between sections at their pages", () => {
    const pages = fs
      .readdirSync(path.join(site, "en"), { recursive: true, encoding: "utf8" })
      .filter((f) => f.endsWith(".html"))
      .map((f) => read(`en/${f.replaceAll("\\", "/")}`));
    expect(pages.some((html) => html.includes('href="../advanced-search/"'))).toBe(true);
  });

  it("reports a missing image and a broken link", async () => {
    const copy = path.join(temp, "broken");
    fs.cpSync(site, copy, { recursive: true });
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

  it("refuses a guide whose languages differ", () => {
    const dir = editedGuide("luminous-user-guide-FR.html", (html) =>
      html.replace('id="own-artwork"', 'id="vos-images"'),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/fr guide/);
  });

  it("refuses an id used twice", () => {
    const dir = editedGuide("luminous-user-guide-EN.html", (html) =>
      html.replace('id="metadata-enrichment"', 'id="own-artwork"'),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/"own-artwork"/);
  });

  it("refuses a heading at another level than in English", () => {
    const dir = editedGuide("luminous-user-guide-FR.html", (html) =>
      html.replace(/<h3( id="own-artwork"[^>]*>.*?)<\/h3>/, "<h2$1</h2>"),
    );
    expect(() => buildGuideSite(path.join(temp, "unused"), dir)).toThrow(/heading levels/);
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
