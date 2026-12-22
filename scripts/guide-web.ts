// Builds the website copy of the user guide (https://esoltys.dev/luminous/guide/)
// from docs/user-guide/ and checks it. Usage: bun run guide:web
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";
import { validateGuideAssets } from "./guide-manifest";
import { checkGuideSite } from "./guide-web/check";
import { readGuide } from "./guide-web/model";
import { renderSite } from "./guide-web/render";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const GUIDE_DIR = path.join(REPO_ROOT, "docs", "user-guide");
const OUT_DIR = path.join(REPO_ROOT, "guide-site");

/** Replaces `outDir` with the website guide built from the guide sources. */
export function buildGuideSite(outDir: string, guideDir: string = GUIDE_DIR): void {
  const guides = readGuide(guideDir);
  // Only ever empties a folder holding an earlier build.
  if (fs.existsSync(outDir) && fs.readdirSync(outDir).length) {
    if (!fs.existsSync(path.join(outDir, "sitemap.xml"))) {
      throw new Error(`${outDir} is not an earlier build of the guide; not overwriting it`);
    }
    fs.rmSync(outDir, { recursive: true, force: true });
  }
  renderSite(guides, guideDir, outDir);
}

export { checkGuideSite };

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  buildGuideSite(OUT_DIR);
  const problems = [
    ...validateGuideAssets().issues.map((issue) => issue.message),
    ...(await checkGuideSite(OUT_DIR)),
  ];
  if (problems.length) {
    console.error(
      problems
        .slice(0, 100)
        .map((p) => `✖ ${p}`)
        .join("\n"),
    );
    console.error(`\n${problems.length} problem(s)`);
    process.exit(1);
  }
  console.log(`✔ Built and checked ${path.relative(REPO_ROOT, OUT_DIR)}/`);
}
