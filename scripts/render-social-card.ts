// Renders docs/luminous-social.html to docs/luminous-social.png (1280×640) and a half-size
// docs/luminous-social_sm.png. Needs Chrome, Edge or Chromium (set LUMINOUS_CHROME to override the
// path) for the page's woff2 fonts, and ImageMagick (`magick`) for the downscale.
import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const page = path.join(root, "docs", "luminous-social.html");
const out = path.join(root, "docs", "luminous-social.png");
const outSmall = path.join(root, "docs", "luminous-social_sm.png");

const candidates = [
  process.env.LUMINOUS_CHROME,
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].filter((p): p is string => !!p);
const browser = candidates.find((p) => fs.existsSync(p));
if (!browser) {
  console.error("[social-card] No Chrome/Edge/Chromium found; set LUMINOUS_CHROME to its path.");
  process.exit(1);
}

function run(cmd: string, args: string[]) {
  const result = spawnSync(cmd, args, { stdio: ["ignore", "ignore", "inherit"] });
  if (result.status !== 0) {
    console.error(
      `[social-card] ${path.basename(cmd)} failed (${result.error?.message ?? `exit ${result.status}`}).`,
    );
    process.exit(1);
  }
}

run(browser, [
  "--headless=new",
  "--hide-scrollbars",
  "--force-device-scale-factor=1",
  // The page loads the app's fonts and icon from sibling folders over file://.
  "--allow-file-access-from-files",
  // Wait for the web fonts before capturing.
  "--virtual-time-budget=5000",
  "--window-size=1280,640",
  `--screenshot=${out}`,
  pathToFileURL(page).href,
]);
run("magick", [out, "-alpha", "off", "-filter", "box", "-resize", "640x320", outSmall]);
console.log(
  `[social-card] Wrote ${path.relative(root, out)} and ${path.relative(root, outSmall)}.`,
);
