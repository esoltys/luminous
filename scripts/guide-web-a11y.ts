// Runs axe over a representative set of the website guide's pages, in light and
// dark, on a desktop and a phone, with search and the phone menu open too. It
// reads the built guide, so run `bun run guide:web` first; then
// `bun run guide:web:a11y`. Needs Playwright's Chromium.
import * as fs from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import * as path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { chromium, type Page } from "playwright";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SITE = path.join(REPO_ROOT, "guide-site");
const AXE = createRequire(import.meta.url).resolve("axe-core/axe.min.js");

/** One of each kind of page and script; the words are searched for on that page. */
const ALL_PAGES = [
  { path: "en/", query: "playlist" },
  { path: "en/now-playing/", query: "equalizer" },
  { path: "en/advanced-search/", query: "artist" },
  { path: "en/reporting-a-problem/", query: "log" },
  { path: "ar/collection/", query: "مكتبة" },
  { path: "zh/sources/", query: "文件夹" },
  { path: "hi/playlists/", query: "गाने" },
  { path: "ru/equalizer/", query: "эквалайзер" },
];
// A language still waiting for a translation (localization-pending.json) is not built.
const PAGES = ALL_PAGES.filter(({ path: page }) =>
  fs.existsSync(path.join(SITE, page.split("/")[0])),
);
const WIDTHS = [1280, 375];
const SCHEMES = ["light", "dark"] as const;
const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css",
  ".js": "text/javascript",
  ".json": "application/json",
  ".svg": "image/svg+xml",
  ".webp": "image/webp",
  ".woff2": "font/woff2",
};

/**
 * What axe finds in the part of the page matching `scope`. With search or the
 * menu open, that is the part on top: the page behind was checked uncovered, and
 * a link the panel's edge happens to cross would count as too small to tap.
 */
async function violations(page: Page, scope: string): Promise<string[]> {
  await page.addScriptTag({ path: AXE });
  const found = await page.evaluate(async (selector) => {
    const { axe } = window as unknown as { axe: typeof import("axe-core") };
    const result = await axe.run(selector, {
      runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"],
    });
    return result.violations.map(
      (v) => `${v.id}: ${v.help} at ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`,
    );
  }, scope);
  return found;
}

if (!fs.existsSync(path.join(SITE, "sitemap.xml"))) {
  console.error("No built guide: run `bun run guide:web` first.");
  process.exit(1);
}

const server = createServer((request, response) => {
  let file = path.join(SITE, decodeURIComponent(new URL(request.url!, "http://x").pathname));
  if (file.endsWith(path.sep)) file += "index.html";
  if (!file.startsWith(SITE) || !fs.existsSync(file)) {
    response.writeHead(404).end();
    return;
  }
  response.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "text/plain" });
  fs.createReadStream(file).pipe(response);
});
await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}/`;

const browser = await chromium.launch();
const problems: string[] = [];
let checks = 0;

async function check(page: Page, state: string, scope = "html") {
  checks++;
  for (const problem of await violations(page, scope)) problems.push(`${state}: ${problem}`);
}

try {
  for (const colorScheme of SCHEMES) {
    for (const width of WIDTHS) {
      const context = await browser.newContext({
        viewport: { width, height: 800 },
        colorScheme,
        reducedMotion: "reduce",
      });
      const page = await context.newPage();
      for (const { path: at, query } of PAGES) {
        const state = `${at} ${colorScheme} ${width}px`;
        await page.goto(base + at);
        await check(page, state);

        const input = page.locator(".guide-search input");
        await input.fill(query);
        await page.locator(".guide-search li a").first().waitFor({ timeout: 10_000 });
        await check(page, `${state}, search results`, ".site-header");
        await input.fill("qqqqqq");
        await page.locator(".guide-search li").first().waitFor({ state: "detached" });
        await check(page, `${state}, no results`, ".site-header");
        await input.press("Escape");

        const menu = page.locator(".nav-toggle");
        if (await menu.isVisible()) {
          await menu.click();
          await page.locator(".sidebar:popover-open").waitFor();
          await check(page, `${state}, menu open`, ".sidebar");
        }
      }
      await context.close();
    }
  }
} finally {
  await browser.close();
  server.close();
}

if (problems.length) {
  console.error(problems.map((p) => `✖ ${p}`).join("\n"));
  console.error(`\n${problems.length} accessibility violation(s)`);
  process.exit(1);
}
console.log(`✔ No accessibility violations in ${checks} page states`);
