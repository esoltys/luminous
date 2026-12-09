import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";
import { storybookTest } from "@storybook/addon-vitest/vitest-plugin";
import { playwright } from "@vitest/browser-playwright";
import viteConfig from "./vite.config.js";
import { A11Y_APPEARANCES, A11Y_DEFAULT_PROJECTS } from "./.storybook/a11yMatrix.ts";

const configDir = path.join(path.dirname(fileURLToPath(import.meta.url)), ".storybook");

/**
 * Renders every story in headless Chromium and runs axe on it
 * (`parameters.a11y` in .storybook/preview.ts), once per appearance in
 * .storybook/a11yMatrix.ts. Kept apart from vite.config.js's jsdom unit tests
 * so `bun run test:run` never needs a browser.
 *
 * `bun run test:a11y` runs System light and dark (A11Y_DEFAULT_PROJECTS); `bun run test:a11y:all-themes`
 * (A11Y_ALL_THEMES=1) runs every theme. Chromium stands in for WebView2; it
 * says nothing about WKWebView or WebKitGTK.
 */
export default defineConfig(async (env) => {
  // The app's Vite setup (SvelteKit, Tailwind, the phosphor optimiser), minus
  // its jsdom test block.
  const { test: _unitTests, ...base } = await viteConfig(env);
  const appearances = process.env.A11Y_ALL_THEMES
    ? A11Y_APPEARANCES
    : A11Y_APPEARANCES.filter((a) => A11Y_DEFAULT_PROJECTS.includes(a.name));

  return {
    ...base,
    test: {
      // A few story files at a time across every project: unbounded, the
      // all-themes run opens a browser session per project per CPU and the
      // later ones time out connecting.
      maxWorkers: 4,
      // Retry transient headless-Chromium/theme-timing flakes once in CI.
      retry: process.env.CI ? 1 : 0,
      projects: appearances.map((appearance) => ({
        extends: true as const,
        plugins: [
          storybookTest({
            configDir,
            initialGlobals: {
              theme: appearance.theme,
              artwork: appearance.artwork ?? "none",
              reducedMotion: appearance.reducedMotion,
            },
          }),
        ],
        test: {
          name: appearance.name,
          browser: {
            enabled: true,
            headless: true,
            // The OS-level setting too, which the component-scoped
            // `@media (prefers-reduced-motion)` blocks follow.
            provider: playwright({
              contextOptions: {
                reducedMotion: appearance.reducedMotion === "reduce" ? "reduce" : "no-preference",
              },
            }),
            instances: [{ browser: "chromium" as const }],
          },
        },
      })),
    },
  };
});
