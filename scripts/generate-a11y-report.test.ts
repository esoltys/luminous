import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import type { A11yAppearance } from "../.storybook/a11yMatrix";
import {
  buildReportData,
  collectFailedAssertions,
  parseAppearanceJson,
  renderReportHtml,
  runAppearanceWithRetry,
  scanSourceInventory,
} from "./generate-a11y-report";

const SAMPLE_APPEARANCE: A11yAppearance = {
  name: "a11y:system-dark",
  theme: "system-dark",
  reducedMotion: "reduce",
};

describe("generate-a11y-report", () => {
  it("parses passing and failing axe results and renders violations into HTML", () => {
    const tmp = mkdtempSync(path.join(os.tmpdir(), "a11y-report-test-"));
    try {
      mkdirSync(path.join(tmp, "src", "lib"), { recursive: true });
      writeFileSync(
        path.join(tmp, "src", "lib", "Button.stories.svelte"),
        `<Story name="Disabled" parameters={{ ...a11yWaivers({ "color-contrast": { reason: "inactive" } }) }} />`,
      );
      writeFileSync(
        path.join(tmp, "src", "lib", "Panel.svelte"),
        `<!-- svelte-ignore a11y_no_noninteractive_tabindex — ARIA splitter -->\n<div tabindex="0"></div>`,
      );

      const data = buildReportData({
        rootDir: tmp,
        generatedAt: "2026-12-07T18:00:00.000Z",
        commit: "abcdef1234567890",
        ref: "v2026.12.1",
        results: [
          {
            appearance: SAMPLE_APPEARANCE,
            json: {
              success: false,
              testResults: [
                {
                  name: path.join(tmp, "src", "lib", "Button.stories.svelte"),
                  startTime: 1000,
                  endTime: 2500,
                  assertionResults: [
                    {
                      title: "Primary",
                      status: "passed",
                      meta: {
                        storyId: "primitives-button--primary",
                        componentName: "Button",
                        reports: [
                          {
                            type: "a11y",
                            result: { testEngine: { version: "4.14.1" }, violations: [] },
                          },
                        ],
                      },
                    },
                    {
                      title: "ContrastFail",
                      status: "failed",
                      meta: {
                        storyId: "primitives-button--contrast-fail",
                        componentName: "Button",
                        reports: [
                          {
                            type: "a11y",
                            result: {
                              testEngine: { version: "4.14.1" },
                              violations: [
                                {
                                  id: "color-contrast",
                                  impact: "serious",
                                  help: "Elements must meet minimum color contrast",
                                  helpUrl:
                                    "https://dequeuniversity.com/rules/axe/4.14/color-contrast",
                                  nodes: [
                                    {
                                      html: "<button>Low</button>",
                                      target: ["button"],
                                      failureSummary: "Fix contrast ratio",
                                    },
                                  ],
                                },
                              ],
                            },
                          },
                        ],
                      },
                    },
                  ],
                },
              ],
            },
          },
        ],
      });

      expect(data.totals.totalChecks).toBe(2);
      expect(data.totals.passedChecks).toBe(1);
      expect(data.totals.failedChecks).toBe(1);
      expect(data.totals.violationCount).toBe(1);
      expect(data.totals.hasFailures).toBe(true);
      expect(data.axeVersion).toBe("4.14.1");
      expect(data.waivers).toHaveLength(1);
      expect(data.svelteIgnores).toHaveLength(1);

      const html = renderReportHtml(data);
      expect(html).toContain("Luminous Accessibility Report");
      expect(html).toContain("WCAG 2.2 AA (WCAG2ICT)");
      expect(html).toContain("v2026.12.1");
      expect(html).toContain("abcdef12");
      expect(html).toContain("color-contrast");
      expect(html).toContain("primitives-button--contrast-fail");
      expect(html).toContain("&lt;button&gt;Low&lt;/button&gt;");
      expect(html).not.toContain("<script");
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  it("marks runner errors as failures even with zero story assertions", () => {
    const parsed = parseAppearanceJson(
      SAMPLE_APPEARANCE,
      { success: false, testResults: [] },
      process.cwd(),
      "Browser session timed out",
    );
    expect(parsed.summary.error).toBe("Browser session timed out");
  });

  it("scans the real repository waivers and svelte-ignore comments", () => {
    const root = path.resolve(import.meta.dirname, "..");
    const inventory = scanSourceInventory(root);
    expect(inventory.waivers.length).toBeGreaterThanOrEqual(2);
    expect(inventory.svelteIgnores.length).toBeGreaterThan(0);
    expect(inventory.svelteIgnores.every((ig) => ig.reason.length > 0)).toBe(true);
  });

  it("omits commit link when commit is unknown", () => {
    const html = renderReportHtml(
      buildReportData({
        rootDir: path.resolve(import.meta.dirname, ".."),
        generatedAt: "2026-12-07T18:00:00.000Z",
        commit: "unknown",
        ref: "main",
        results: [{ appearance: SAMPLE_APPEARANCE, json: { success: true, testResults: [] } }],
      }),
    );
    expect(html).not.toContain("/commit/unknown");
    expect(html).toContain("<code>unknown</code>");
  });

  it("collects non-violation story failure details and runner errors", () => {
    const root = process.cwd();
    const failures = collectFailedAssertions(
      SAMPLE_APPEARANCE,
      {
        success: false,
        testResults: [
          {
            name: path.join(root, "src", "lib", "components", "SongRating.stories.svelte"),
            assertionResults: [
              { title: "Heart style", status: "passed" },
              {
                title: "Reduced motion",
                status: "failed",
                failureMessages: ["Error: Test timed out in 5000ms."],
              },
            ],
          },
        ],
      },
      root,
    );
    expect(failures).toEqual([
      {
        appearanceName: "a11y:system-dark",
        file: "src/lib/components/SongRating.stories.svelte",
        storyTitle: "Reduced motion",
        messages: ["Error: Test timed out in 5000ms."],
      },
    ]);

    const runnerFailures = collectFailedAssertions(
      SAMPLE_APPEARANCE,
      { success: false, testResults: [] },
      root,
      "Browser session timed out",
    );
    expect(runnerFailures).toEqual([
      {
        appearanceName: "a11y:system-dark",
        file: "",
        storyTitle: "(runner)",
        messages: ["Browser session timed out"],
      },
    ]);
  });

  it("retries a failed appearance once and skips retry when passing", () => {
    let attempts = 0;
    const recovered = runAppearanceWithRetry(
      SAMPLE_APPEARANCE,
      "ignored.json",
      () => {
        attempts += 1;
        if (attempts === 1) {
          return {
            json: {
              success: false,
              testResults: [
                {
                  name: "SongRating.stories.svelte",
                  assertionResults: [
                    { title: "Heart style", status: "failed", failureMessages: ["flake"] },
                  ],
                },
              ],
            },
          };
        }
        return {
          json: {
            success: true,
            testResults: [
              {
                name: "SongRating.stories.svelte",
                assertionResults: [{ title: "Heart style", status: "passed" }],
              },
            ],
          },
        };
      },
      process.cwd(),
    );
    expect(attempts).toBe(2);
    expect(recovered.json.success).toBe(true);

    let passAttempts = 0;
    runAppearanceWithRetry(
      SAMPLE_APPEARANCE,
      "ignored.json",
      () => {
        passAttempts += 1;
        return {
          json: {
            success: true,
            testResults: [
              {
                name: "SongRating.stories.svelte",
                assertionResults: [{ title: "Heart style", status: "passed" }],
              },
            ],
          },
        };
      },
      process.cwd(),
    );
    expect(passAttempts).toBe(1);
  });
});
