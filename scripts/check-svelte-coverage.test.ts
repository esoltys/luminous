// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { findUncheckedSvelteFiles } from "./check-svelte-coverage.ts";

const MAPPER = { package: "@sveltejs/ts-content-mapper", include: ["src/**/*"] };
// Each case starts the real compiler and content mapper.
const TIMEOUT_MS = 30_000;

describe("findUncheckedSvelteFiles (#522)", () => {
  let root: string;

  function project(tsconfig: object) {
    writeFileSync(join(root, "tsconfig.json"), JSON.stringify(tsconfig));
  }

  beforeEach(() => {
    // Inside the project (gitignored), so the content mapper resolves.
    const cacheDir = join(import.meta.dirname, "..", ".svelte-kit");
    mkdirSync(cacheDir, { recursive: true });
    root = realpathSync(mkdtempSync(join(cacheDir, "svelte-coverage-")));
    mkdirSync(join(root, "src/nested"), { recursive: true });
    writeFileSync(
      join(root, "src/main.ts"),
      `import Used from "./Used.svelte";\nexport default Used;\n`,
    );
    writeFileSync(join(root, "src/Used.svelte"), "<p>used</p>\n");
    // Imported by nothing, like a story or a route.
    writeFileSync(join(root, "src/nested/Alone.stories.svelte"), "<p>alone</p>\n");
  });

  afterEach(() => {
    rmSync(root, { recursive: true, force: true });
  });

  it(
    "reports nothing when the config includes every component",
    () => {
      project({ contentMappers: [MAPPER], include: ["src"] });
      expect(findUncheckedSvelteFiles(root)).toEqual([]);
    },
    TIMEOUT_MS,
  );

  it(
    "reports an excluded component that nothing imports",
    () => {
      project({ contentMappers: [MAPPER], include: ["src"], exclude: ["src/nested"] });
      expect(findUncheckedSvelteFiles(root)).toEqual(["src/nested/Alone.stories.svelte"]);
    },
    TIMEOUT_MS,
  );

  it(
    "reports every component when no content mapper is registered",
    () => {
      project({ include: ["src"] });
      expect(findUncheckedSvelteFiles(root)).toEqual([
        "src/Used.svelte",
        "src/nested/Alone.stories.svelte",
      ]);
    },
    TIMEOUT_MS,
  );
});
