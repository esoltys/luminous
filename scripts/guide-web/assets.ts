// Publishes everything the pages load: styles, scripts, fonts and screenshots.
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as path from "node:path";
import type { LanguageGuide } from "./model";

const HERE = import.meta.dirname;
const FONTS_DIR = path.resolve(HERE, "..", "..", "src", "lib", "fonts");
const FONT_FAMILIES = ["expose", "fira-sans"];

/** Versions of the styles and scripts, by file name, for their URLs. */
export type AssetVersions = ReadonlyMap<string, string>;

/** A file's version for its URL: it changes with the content, not with how the
    checkout ends its lines. */
export function contentVersion(content: string): string {
  return createHash("sha256").update(content.replaceAll("\r\n", "\n")).digest("hex").slice(0, 8);
}

export function publishAssets(
  guides: readonly LanguageGuide[],
  guideDir: string,
  outDir: string,
): AssetVersions {
  const copy = (from: string, to: string) => {
    fs.mkdirSync(path.dirname(path.join(outDir, to)), { recursive: true });
    fs.copyFileSync(from, path.join(outDir, to));
  };

  // The query string makes a changed file be fetched again even though GitHub
  // Pages lets browsers keep the old one.
  const versions = new Map<string, string>();
  for (const source of [
    path.join(guideDir, "guide.css"),
    path.join(guideDir, "guide.js"),
    path.join(HERE, "site.css"),
    path.join(HERE, "site.js"),
    path.join(HERE, "search.js"),
  ]) {
    const name = path.basename(source);
    copy(source, `static/${name}`);
    versions.set(name, contentVersion(fs.readFileSync(source, "utf8")));
  }
  for (const name of ["luminous-mark.svg", "signature.svg"]) {
    copy(path.join(guideDir, name), `static/${name}`);
  }
  for (const family of FONT_FAMILIES) {
    const fonts = path.join(FONTS_DIR, family);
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

  return versions;
}
