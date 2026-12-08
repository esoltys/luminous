/**
 * Generates a self-contained static HTML accessibility report (`a11y-report/index.html`)
 * from the Storybook + axe-core WCAG 2.2 AA runs across all appearances in
 * `.storybook/a11yMatrix.ts`, together with an inventory of active `a11yWaivers()`
 * and `svelte-ignore a11y_*` suppressions.
 *
 * Usage:
 *   bun run report:a11y
 *   bun run report:a11y -- --out a11y-report
 *   bun run report:a11y -- --from-json path/to/json-dir
 */
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { A11Y_APPEARANCES, type A11yAppearance } from "../.storybook/a11yMatrix";
import { findA11yIgnores, type A11yIgnoreMatch } from "./lint-a11y-ignores";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const REPO_URL = "https://github.com/esoltys/luminous";

export interface AxeNodeSnapshot {
  html: string;
  target: string[];
  failureSummary: string;
}

export interface FailedAssertionEntry {
  appearanceName: string;
  file: string;
  storyTitle: string;
  messages: string[];
}

export interface ViolationEntry {
  appearanceName: string;
  theme: string;
  artwork?: string;
  reducedMotion: "full" | "reduce";
  storyId: string;
  storyTitle: string;
  componentName: string;
  file: string;
  ruleId: string;
  impact: string;
  description: string;
  help: string;
  helpUrl: string;
  nodes: AxeNodeSnapshot[];
}

export interface AppearanceSummary {
  appearance: A11yAppearance;
  passedStories: number;
  failedStories: number;
  totalStories: number;
  durationMs: number;
  error?: string;
}

export interface WaiverEntry {
  file: string;
  story: string;
  ruleId: string;
  issue?: number;
  reason?: string;
}

export type SvelteIgnoreEntry = Omit<A11yIgnoreMatch, "raw">;

export interface A11yReportData {
  generatedAt: string;
  commit: string;
  ref: string;
  axeVersion: string;
  target: string;
  appearances: AppearanceSummary[];
  violations: ViolationEntry[];
  waivers: WaiverEntry[];
  svelteIgnores: SvelteIgnoreEntry[];
  totals: {
    totalChecks: number;
    passedChecks: number;
    failedChecks: number;
    violationCount: number;
    waiverCount: number;
    svelteIgnoreCount: number;
    hasFailures: boolean;
  };
}

interface RawAxeNode {
  html?: string;
  target?: unknown[];
  failureSummary?: string;
}

interface RawAxeViolation {
  id?: string;
  impact?: string | null;
  description?: string;
  help?: string;
  helpUrl?: string;
  nodes?: RawAxeNode[];
}

interface RawVitestJson {
  success?: boolean;
  testResults?: Array<{
    name?: string;
    startTime?: number;
    endTime?: number;
    status?: string;
    message?: string;
    assertionResults?: Array<{
      fullName?: string;
      title?: string;
      status?: string;
      failureMessages?: string[];
      meta?: {
        storyId?: string;
        componentName?: string;
        reports?: Array<{
          type?: string;
          result?: {
            testEngine?: { version?: string };
            violations?: RawAxeViolation[];
          };
        }>;
      };
    }>;
  }>;
}

function walkFiles(dir: string, suffix: string): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walkFiles(full, suffix));
    } else if (entry.name.endsWith(suffix)) {
      out.push(full);
    }
  }
  return out;
}

function toPosixRelative(rootDir: string, filePath: string): string {
  return path.relative(rootDir, filePath).replace(/\\/g, "/");
}

/**
 * Scans `src/` for `a11yWaivers({...})` in `*.stories.svelte` and
 * `svelte-ignore a11y_*` comments in `*.svelte`.
 */
export function scanSourceInventory(rootDir: string): {
  waivers: WaiverEntry[];
  svelteIgnores: SvelteIgnoreEntry[];
} {
  const srcDir = path.join(rootDir, "src");
  const waivers: WaiverEntry[] = [];

  for (const file of walkFiles(srcDir, ".stories.svelte").sort()) {
    const text = readFileSync(file, "utf8");
    const rel = toPosixRelative(rootDir, file);
    const waiverBlocks = text.matchAll(/a11yWaivers\(\s*\{([\s\S]*?)\}\s*\)/g);
    for (const block of waiverBlocks) {
      const before = text.slice(0, block.index);
      const storyMatches = [...before.matchAll(/<Story\b[^>]*\bname="([^"]+)"/g)];
      const story = storyMatches.length > 0 ? storyMatches[storyMatches.length - 1][1] : "Meta";
      const rules = block[1].matchAll(
        /["']([^"']+)["']\s*:\s*\{\s*(issue\s*:\s*(\d+)|reason\s*:\s*["']([^"']+)["'])\s*,?\s*\}/g,
      );
      for (const rule of rules) {
        waivers.push({
          file: rel,
          story,
          ruleId: rule[1],
          ...(rule[3] ? { issue: Number(rule[3]) } : {}),
          ...(rule[4] ? { reason: rule[4] } : {}),
        });
      }
    }
  }

  const svelteIgnores = findA11yIgnores(rootDir).map(({ raw: _raw, ...entry }) => entry);
  return { waivers, svelteIgnores };
}

/**
 * Parses one appearance's Vitest JSON output into a summary and any axe violations.
 */
export function parseAppearanceJson(
  appearance: A11yAppearance,
  raw: RawVitestJson,
  rootDir: string,
  runError?: string,
): { summary: AppearanceSummary; violations: ViolationEntry[]; axeVersion?: string } {
  let passedStories = 0;
  let failedStories = 0;
  let durationMs = 0;
  let axeVersion: string | undefined;
  const violations: ViolationEntry[] = [];

  for (const fileResult of raw.testResults ?? []) {
    if (typeof fileResult.startTime === "number" && typeof fileResult.endTime === "number") {
      durationMs += Math.max(0, fileResult.endTime - fileResult.startTime);
    }
    const relFile = fileResult.name ? toPosixRelative(rootDir, fileResult.name) : "";
    for (const assertion of fileResult.assertionResults ?? []) {
      const a11yReport = assertion.meta?.reports?.find((r) => r.type === "a11y")?.result;
      if (!axeVersion && a11yReport?.testEngine?.version) {
        axeVersion = a11yReport.testEngine.version;
      }
      if (assertion.status === "passed") {
        passedStories += 1;
      } else {
        failedStories += 1;
      }
      for (const v of a11yReport?.violations ?? []) {
        violations.push({
          appearanceName: appearance.name,
          theme: appearance.theme,
          artwork: appearance.artwork,
          reducedMotion: appearance.reducedMotion,
          storyId: assertion.meta?.storyId ?? "",
          storyTitle: assertion.title ?? assertion.fullName ?? "",
          componentName: assertion.meta?.componentName ?? "",
          file: relFile,
          ruleId: v.id ?? "unknown",
          impact: v.impact ?? "unknown",
          description: v.description ?? "",
          help: v.help ?? "",
          helpUrl: v.helpUrl ?? "",
          nodes: (v.nodes ?? []).map((n) => ({
            html: n.html ?? "",
            target: (n.target ?? []).map(String),
            failureSummary: n.failureSummary ?? "",
          })),
        });
      }
    }
  }

  const totalStories = passedStories + failedStories;
  const error =
    runError ??
    (raw.success === false && failedStories === 0
      ? "Vitest reported a runner error before completing all stories."
      : undefined);

  return {
    summary: {
      appearance,
      passedStories,
      failedStories,
      totalStories,
      durationMs: Math.round(durationMs),
      ...(error ? { error } : {}),
    },
    violations,
    axeVersion,
  };
}

/**
 * Collects human-readable details for every failed story or runner error in one
 * appearance's Vitest JSON output, so non-violation failures are visible in CI logs.
 */
export function collectFailedAssertions(
  appearance: A11yAppearance,
  raw: RawVitestJson,
  rootDir: string,
  runError?: string,
): FailedAssertionEntry[] {
  const failures: FailedAssertionEntry[] = [];
  for (const fileResult of raw.testResults ?? []) {
    const relFile = fileResult.name ? toPosixRelative(rootDir, fileResult.name) : "";
    const assertions = fileResult.assertionResults ?? [];
    for (const assertion of assertions) {
      if (assertion.status !== "passed") {
        failures.push({
          appearanceName: appearance.name,
          file: relFile,
          storyTitle: assertion.title ?? assertion.fullName ?? "(unknown)",
          messages: assertion.failureMessages ?? [],
        });
      }
    }
    if (fileResult.status === "failed" && assertions.length === 0 && fileResult.message) {
      failures.push({
        appearanceName: appearance.name,
        file: relFile,
        storyTitle: "(suite)",
        messages: [fileResult.message],
      });
    }
  }
  if (runError) {
    failures.push({
      appearanceName: appearance.name,
      file: "",
      storyTitle: "(runner)",
      messages: [runError],
    });
  } else if (raw.success === false && failures.length === 0) {
    failures.push({
      appearanceName: appearance.name,
      file: "",
      storyTitle: "(runner)",
      messages: ["Vitest reported a runner error before completing all stories."],
    });
  }
  return failures;
}

function logFailedAssertions(failures: FailedAssertionEntry[]): void {
  for (const f of failures) {
    const location = f.file ? `${f.file} > ${f.storyTitle}` : f.storyTitle;
    console.error(`[report:a11y] FAIL [${f.appearanceName}] ${location}`);
    for (const msg of f.messages) {
      console.error(msg.trimEnd());
    }
  }
}

export function buildReportData(params: {
  results: Array<{ appearance: A11yAppearance; json: RawVitestJson; error?: string }>;
  rootDir: string;
  generatedAt: string;
  commit: string;
  ref: string;
}): A11yReportData {
  const appearances: AppearanceSummary[] = [];
  const violations: ViolationEntry[] = [];
  let axeVersion = "unknown";

  for (const item of params.results) {
    const parsed = parseAppearanceJson(item.appearance, item.json, params.rootDir, item.error);
    appearances.push(parsed.summary);
    violations.push(...parsed.violations);
    if (axeVersion === "unknown" && parsed.axeVersion) {
      axeVersion = parsed.axeVersion;
    }
  }

  const { waivers, svelteIgnores } = scanSourceInventory(params.rootDir);
  const passedChecks = appearances.reduce((sum, a) => sum + a.passedStories, 0);
  const failedChecks = appearances.reduce((sum, a) => sum + a.failedStories, 0);
  const totalChecks = passedChecks + failedChecks;
  const hasRunnerError = appearances.some((a) => Boolean(a.error) || a.totalStories === 0);

  return {
    generatedAt: params.generatedAt,
    commit: params.commit,
    ref: params.ref,
    axeVersion,
    target: "WCAG 2.2 AA (WCAG2ICT)",
    appearances,
    violations,
    waivers,
    svelteIgnores,
    totals: {
      totalChecks,
      passedChecks,
      failedChecks,
      violationCount: violations.length,
      waiverCount: waivers.length,
      svelteIgnoreCount: svelteIgnores.length,
      hasFailures: failedChecks > 0 || violations.length > 0 || hasRunnerError,
    },
  };
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function formatDuration(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

/**
 * Renders a self-contained static HTML page with inline CSS and no external
 * requests or scripts.
 */
export function renderReportHtml(data: A11yReportData): string {
  const statusLabel = data.totals.hasFailures ? "FAIL" : "PASS";
  const statusSymbol = data.totals.hasFailures ? "✗" : "✓";
  const statusClass = data.totals.hasFailures ? "badge--fail" : "badge--pass";
  const shortCommit = data.commit.slice(0, 8);
  const commitHtml =
    data.commit !== "unknown"
      ? `<a href="${REPO_URL}/commit/${escapeHtml(data.commit)}"><code>${escapeHtml(shortCommit)}</code></a>`
      : `<code>unknown</code>`;
  const formattedDate = data.generatedAt.replace("T", " ").replace(/\.\d+Z$/, " UTC");

  const appearanceRows = data.appearances
    .map((a) => {
      const ok = !a.error && a.failedStories === 0 && a.totalStories > 0;
      const badge = ok
        ? `<span class="badge badge--pass">✓ Pass</span>`
        : `<span class="badge badge--fail">✗ Fail</span>`;
      const artwork = a.appearance.artwork ? escapeHtml(a.appearance.artwork) : "—";
      const motion = a.appearance.reducedMotion === "reduce" ? "Reduced" : "Full";
      const note = a.error ? `<div class="note-error">${escapeHtml(a.error)}</div>` : "";
      return `<tr>
        <td><code>${escapeHtml(a.appearance.name)}</code>${note}</td>
        <td>${escapeHtml(a.appearance.theme)}</td>
        <td>${artwork}</td>
        <td>${motion}</td>
        <td class="num">${a.passedStories}</td>
        <td class="num">${a.failedStories}</td>
        <td class="num">${a.totalStories}</td>
        <td class="num">${formatDuration(a.durationMs)}</td>
        <td>${badge}</td>
      </tr>`;
    })
    .join("\n");

  const violationsSection =
    data.violations.length === 0
      ? `<p class="empty-ok">✓ Zero axe violations across all ${data.totals.totalChecks.toLocaleString("en-US")} story checks.</p>`
      : `<div class="violations-list">
          ${data.violations
            .map((v) => {
              const nodesHtml = v.nodes
                .map(
                  (n) => `<li class="node-item">
                    <div><strong>Target:</strong> <code>${escapeHtml(n.target.join(" "))}</code></div>
                    <pre><code>${escapeHtml(n.html)}</code></pre>
                    ${n.failureSummary ? `<p class="failure-summary">${escapeHtml(n.failureSummary)}</p>` : ""}
                  </li>`,
                )
                .join("\n");
              return `<article class="violation-card">
                <header class="violation-card__header">
                  <div>
                    <span class="badge badge--fail">${escapeHtml(v.impact)}</span>
                    <strong><code>${escapeHtml(v.ruleId)}</code></strong>
                    — ${escapeHtml(v.storyId || v.storyTitle)}
                  </div>
                  <code>${escapeHtml(v.appearanceName)}</code>
                </header>
                <p>${escapeHtml(v.help || v.description)}${v.helpUrl ? ` (<a href="${escapeHtml(v.helpUrl)}">Rule docs</a>)` : ""}</p>
                ${v.file ? `<p class="meta-line">Source: <code>${escapeHtml(v.file)}</code></p>` : ""}
                ${nodesHtml ? `<ul class="node-list">${nodesHtml}</ul>` : ""}
              </article>`;
            })
            .join("\n")}
        </div>`;

  const waiversRows =
    data.waivers.length === 0
      ? `<tr><td colspan="4">No active story waivers.</td></tr>`
      : data.waivers
          .map((w) => {
            const refHtml = w.issue
              ? `<a href="${REPO_URL}/issues/${w.issue}">#${w.issue}</a>`
              : escapeHtml(w.reason ?? "");
            return `<tr>
              <td><code>${escapeHtml(w.file)}</code></td>
              <td>${escapeHtml(w.story)}</td>
              <td><code>${escapeHtml(w.ruleId)}</code></td>
              <td>${refHtml}</td>
            </tr>`;
          })
          .join("\n");

  const ignoresRows =
    data.svelteIgnores.length === 0
      ? `<tr><td colspan="3">No compiler suppressions.</td></tr>`
      : data.svelteIgnores
          .map(
            (ig) => `<tr>
              <td><code>${escapeHtml(ig.file)}:${ig.line}</code></td>
              <td>${ig.codes.map((c) => `<code>${escapeHtml(c)}</code>`).join(", ")}</td>
              <td>${escapeHtml(ig.reason)}</td>
            </tr>`,
          )
          .join("\n");

  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Luminous Accessibility Report — ${escapeHtml(data.target)}</title>
  <style>
    :root {
      --bg: #141519;
      --surface: #1c1e24;
      --surface-alt: #23262e;
      --border: #323642;
      --text: #f1f3f8;
      --text-muted: #b3b9c9;
      --accent: #7aa2f7;
      --pass-bg: #143325;
      --pass-text: #7ee2b8;
      --pass-border: #2a6f4e;
      --fail-bg: #3b171c;
      --fail-text: #ffb3ba;
      --fail-border: #8b323c;
    }
    @media (prefers-color-scheme: light) {
      :root {
        --bg: #f7f8fa;
        --surface: #ffffff;
        --surface-alt: #f0f2f6;
        --border: #d5dae3;
        --text: #16181d;
        --text-muted: #4b5263;
        --accent: #1d4ed8;
        --pass-bg: #e7f6ee;
        --pass-text: #0f5132;
        --pass-border: #86efac;
        --fail-bg: #fdecec;
        --fail-text: #842029;
        --fail-border: #f5b5bc;
      }
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
      background: var(--bg);
      color: var(--text);
      line-height: 1.55;
    }
    a { color: var(--accent); }
    a:focus-visible, summary:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    code, pre {
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 0.9em;
    }
    pre {
      background: var(--surface-alt);
      border: 1px solid var(--border);
      border-radius: 6px;
      padding: 0.75rem;
      overflow-x: auto;
      margin: 0.5rem 0;
    }
    .container {
      max-width: 1080px;
      margin: 0 auto;
      padding: 2rem 1.25rem 4rem;
    }
    .page-header {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      align-items: flex-start;
      gap: 1rem;
      border-bottom: 1px solid var(--border);
      padding-bottom: 1.25rem;
      margin-bottom: 1.75rem;
    }
    .page-header h1 {
      margin: 0 0 0.25rem;
      font-size: 1.75rem;
      line-height: 1.2;
    }
    .subtitle {
      margin: 0;
      color: var(--text-muted);
    }
    .badge {
      display: inline-flex;
      align-items: center;
      gap: 0.3rem;
      padding: 0.2rem 0.6rem;
      border-radius: 999px;
      font-size: 0.85rem;
      font-weight: 600;
      border: 1px solid transparent;
    }
    .badge--pass {
      background: var(--pass-bg);
      color: var(--pass-text);
      border-color: var(--pass-border);
    }
    .badge--fail {
      background: var(--fail-bg);
      color: var(--fail-text);
      border-color: var(--fail-border);
    }
    .stats-grid {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
      gap: 0.85rem;
      margin-bottom: 2rem;
    }
    .stat-card {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 0.9rem 1rem;
    }
    .stat-card__label {
      font-size: 0.8rem;
      text-transform: uppercase;
      letter-spacing: 0.04em;
      color: var(--text-muted);
      margin-bottom: 0.25rem;
    }
    .stat-card__value {
      font-size: 1.35rem;
      font-weight: 700;
    }
    section { margin-bottom: 2.25rem; }
    h2 {
      font-size: 1.2rem;
      margin: 0 0 0.75rem;
    }
    .table-wrap {
      overflow-x: auto;
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
    }
    table {
      width: 100%;
      border-collapse: collapse;
      text-align: left;
      font-size: 0.92rem;
    }
    th, td {
      padding: 0.65rem 0.85rem;
      border-bottom: 1px solid var(--border);
      vertical-align: top;
    }
    th {
      background: var(--surface-alt);
      font-weight: 600;
    }
    tr:last-child td { border-bottom: none; }
    .num { text-align: right; font-variant-numeric: tabular-nums; }
    .empty-ok {
      background: var(--pass-bg);
      color: var(--pass-text);
      border: 1px solid var(--pass-border);
      border-radius: 10px;
      padding: 0.9rem 1rem;
      font-weight: 600;
    }
    .note-error {
      color: var(--fail-text);
      font-size: 0.85rem;
      margin-top: 0.25rem;
    }
    .violation-card {
      background: var(--surface);
      border: 1px solid var(--fail-border);
      border-radius: 10px;
      padding: 1rem;
      margin-bottom: 1rem;
    }
    .violation-card__header {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      gap: 0.5rem;
      margin-bottom: 0.5rem;
    }
    .meta-line {
      color: var(--text-muted);
      font-size: 0.88rem;
    }
    details {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 0.75rem 1rem;
    }
    summary {
      cursor: pointer;
      font-weight: 600;
    }
    details[open] summary { margin-bottom: 0.75rem; }
    .footer-note {
      color: var(--text-muted);
      font-size: 0.9rem;
      border-top: 1px solid var(--border);
      padding-top: 1.25rem;
    }
  </style>
</head>
<body>
  <div class="container">
    <header class="page-header">
      <div>
        <h1>Luminous Accessibility Report</h1>
        <p class="subtitle">
          Target: <strong>${escapeHtml(data.target)}</strong> ·
          Ref: <code>${escapeHtml(data.ref)}</code> ·
          Commit: ${commitHtml} ·
          Generated: ${escapeHtml(formattedDate)}
        </p>
      </div>
      <span class="badge ${statusClass}" aria-label="Overall status: ${statusLabel}">${statusSymbol} ${statusLabel}</span>
    </header>

    <main>
      <section aria-labelledby="summary-heading">
        <h2 id="summary-heading">Summary</h2>
        <div class="stats-grid">
          <div class="stat-card">
            <div class="stat-card__label">Story checks</div>
            <div class="stat-card__value">${data.totals.passedChecks.toLocaleString("en-US")} / ${data.totals.totalChecks.toLocaleString("en-US")}</div>
          </div>
          <div class="stat-card">
            <div class="stat-card__label">Axe violations</div>
            <div class="stat-card__value">${data.totals.violationCount}</div>
          </div>
          <div class="stat-card">
            <div class="stat-card__label">Appearances</div>
            <div class="stat-card__value">${data.appearances.length}</div>
          </div>
          <div class="stat-card">
            <div class="stat-card__label">Story waivers</div>
            <div class="stat-card__value">${data.totals.waiverCount}</div>
          </div>
          <div class="stat-card">
            <div class="stat-card__label">Svelte ignores</div>
            <div class="stat-card__value">${data.totals.svelteIgnoreCount}</div>
          </div>
          <div class="stat-card">
            <div class="stat-card__label">axe-core</div>
            <div class="stat-card__value">${escapeHtml(data.axeVersion)}</div>
          </div>
        </div>
      </section>

      <section aria-labelledby="appearances-heading">
        <h2 id="appearances-heading">Results by Theme &amp; Reduced-Motion Mode</h2>
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Project</th>
                <th scope="col">Theme</th>
                <th scope="col">Artwork</th>
                <th scope="col">Motion</th>
                <th scope="col" class="num">Passed</th>
                <th scope="col" class="num">Failed</th>
                <th scope="col" class="num">Total</th>
                <th scope="col" class="num">Duration</th>
                <th scope="col">Status</th>
              </tr>
            </thead>
            <tbody>
              ${appearanceRows}
            </tbody>
          </table>
        </div>
      </section>

      <section aria-labelledby="violations-heading">
        <h2 id="violations-heading">Violations by Story &amp; Rule</h2>
        ${violationsSection}
      </section>

      <section aria-labelledby="waivers-heading">
        <h2 id="waivers-heading">Documented Story Waivers (<code>a11yWaivers</code>)</h2>
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Story file</th>
                <th scope="col">Story</th>
                <th scope="col">Rule</th>
                <th scope="col">Tracking issue / rationale</th>
              </tr>
            </thead>
            <tbody>
              ${waiversRows}
            </tbody>
          </table>
        </div>
      </section>

      <section aria-labelledby="ignores-heading">
        <h2 id="ignores-heading">Documented Compiler Suppressions (<code>svelte-ignore a11y_*</code>)</h2>
        <details>
          <summary>View all ${data.totals.svelteIgnoreCount} documented suppressions</summary>
          <div class="table-wrap">
            <table>
              <thead>
                <tr>
                  <th scope="col">Location</th>
                  <th scope="col">Code(s)</th>
                  <th scope="col">Rationale</th>
                </tr>
              </thead>
              <tbody>
                ${ignoresRows}
              </tbody>
            </table>
          </div>
        </details>
      </section>

      <section aria-labelledby="scope-heading" class="footer-note">
        <h2 id="scope-heading">Scope &amp; Methodology</h2>
        <p>
          Automated checks run <a href="https://github.com/dequelabs/axe-core">axe-core</a> against every
          <a href="https://esoltys.dev/luminous/storybook/">Storybook</a> story in headless Chromium
          (standing in for WebView2; WKWebView and WebKitGTK are not tested here). Screen-reader
          announcements, focus order across view/dialog transitions, and native OS chrome outside the
          webview are verified manually.
        </p>
      </section>
    </main>
  </div>
</body>
</html>
`;
}

function getGitValue(args: string[], fallback: string): string {
  try {
    return execFileSync("git", args, { cwd: ROOT, encoding: "utf8" }).trim() || fallback;
  } catch {
    return fallback;
  }
}

function parseCliArgs(argv: string[]): {
  outDir: string;
  fromJsonDir?: string;
  only?: Set<string>;
} {
  let outDir = path.join(ROOT, "a11y-report");
  let fromJsonDir: string | undefined;
  let only: Set<string> | undefined;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--out" && argv[i + 1]) {
      outDir = path.resolve(ROOT, argv[i + 1]);
      i += 1;
    } else if (arg === "--from-json" && argv[i + 1]) {
      fromJsonDir = path.resolve(ROOT, argv[i + 1]);
      i += 1;
    } else if (arg === "--only" && argv[i + 1]) {
      only = new Set(
        argv[i + 1]
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      );
      i += 1;
    }
  }
  return { outDir, fromJsonDir, only };
}

function runAppearanceVitest(
  appearance: A11yAppearance,
  jsonPath: string,
): { json: RawVitestJson; error?: string } {
  const proc = spawnSync(
    process.execPath,
    [
      "x",
      "vitest",
      "run",
      "--config",
      "vitest.storybook.config.ts",
      "--project",
      appearance.name,
      "--reporter=json",
      "--outputFile",
      jsonPath,
    ],
    {
      cwd: ROOT,
      env: { ...process.env, A11Y_ALL_THEMES: "1" },
      stdio: "inherit",
    },
  );

  let json: RawVitestJson = {};
  try {
    json = JSON.parse(readFileSync(jsonPath, "utf8")) as RawVitestJson;
  } catch {
    return {
      json,
      error: `Vitest exited with status ${proc.status ?? "unknown"} without writing JSON output.`,
    };
  }

  if (proc.status !== 0 && !json.testResults?.some((t) => (t.assertionResults?.length ?? 0) > 0)) {
    return { json, error: `Vitest exited with status ${proc.status ?? "unknown"}.` };
  }
  return { json };
}

function appearanceHasFailure(json: RawVitestJson, error?: string): boolean {
  if (error || json.success === false) return true;
  let totalStories = 0;
  for (const fileResult of json.testResults ?? []) {
    for (const assertion of fileResult.assertionResults ?? []) {
      totalStories += 1;
      if (assertion.status !== "passed") return true;
    }
  }
  return totalStories === 0;
}

/**
 * Runs one appearance and retries it once if any story or runner error occurred,
 * logging the initial failures so transient flakes are still diagnosable.
 */
export function runAppearanceWithRetry(
  appearance: A11yAppearance,
  jsonPath: string,
  runFn: (
    appearance: A11yAppearance,
    jsonPath: string,
  ) => { json: RawVitestJson; error?: string } = runAppearanceVitest,
  rootDir = ROOT,
): { json: RawVitestJson; error?: string } {
  const first = runFn(appearance, jsonPath);
  if (!appearanceHasFailure(first.json, first.error)) {
    return first;
  }
  logFailedAssertions(collectFailedAssertions(appearance, first.json, rootDir, first.error));
  console.warn(`[report:a11y] ${appearance.name} had failures; retrying once...`);
  return runFn(appearance, jsonPath);
}

function main() {
  const { outDir, fromJsonDir, only } = parseCliArgs(process.argv.slice(2));
  if (only) {
    const known = new Set(A11Y_APPEARANCES.map((a) => a.name));
    const unknown = [...only].filter((name) => !known.has(name));
    if (unknown.length > 0) {
      throw new Error(
        `Unknown --only appearance(s): ${unknown.join(", ")}. Valid: ${[...known].join(", ")}`,
      );
    }
  }
  const appearances = only ? A11Y_APPEARANCES.filter((a) => only.has(a.name)) : A11Y_APPEARANCES;

  const tempDir = fromJsonDir ? undefined : mkdtempSync(path.join(os.tmpdir(), "luminous-a11y-"));
  const jsonDir = fromJsonDir ?? tempDir!;

  try {
    const results = appearances.map((appearance) => {
      const safeName = appearance.name.replace(/[^a-zA-Z0-9._-]/g, "_");
      const jsonPath = path.join(jsonDir, `${safeName}.json`);
      if (fromJsonDir) {
        const json = JSON.parse(readFileSync(jsonPath, "utf8")) as RawVitestJson;
        return { appearance, json };
      }
      console.log(`\n[report:a11y] Running ${appearance.name}...`);
      const { json, error } = runAppearanceWithRetry(appearance, jsonPath);
      return { appearance, json, error };
    });

    const commit = process.env.GITHUB_SHA || getGitValue(["rev-parse", "HEAD"], "unknown");
    const ref =
      process.env.GITHUB_REF_NAME || getGitValue(["rev-parse", "--abbrev-ref", "HEAD"], "main");

    const data = buildReportData({
      results,
      rootDir: ROOT,
      generatedAt: new Date().toISOString(),
      commit,
      ref,
    });

    mkdirSync(outDir, { recursive: true });
    const outFile = path.join(outDir, "index.html");
    writeFileSync(outFile, renderReportHtml(data), "utf8");
    console.log(`\n[report:a11y] Wrote ${toPosixRelative(ROOT, outFile)}`);
    console.log(
      `[report:a11y] ${data.totals.passedChecks}/${data.totals.totalChecks} checks passed, ${data.totals.violationCount} violations.`,
    );

    if (data.totals.hasFailures) {
      for (const r of results) {
        logFailedAssertions(collectFailedAssertions(r.appearance, r.json, ROOT, r.error));
      }
      process.exitCode = 1;
    }
  } finally {
    if (tempDir) {
      rmSync(tempDir, { recursive: true, force: true });
    }
  }
}

if (import.meta.main) {
  main();
}
