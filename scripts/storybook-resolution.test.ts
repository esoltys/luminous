// @vitest-environment node
import { afterEach, beforeEach, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseConfigFileTextToJson } from "typescript";

// The copy Storybook itself uses. Its own wrapper (storybook/internal/common)
// can't be imported here: Vitest selects browser builds, and the parser it also
// loads has none installed.
const { ResolverFactory } = createRequire(
  createRequire(import.meta.url).resolve("storybook/package.json"),
)("oxc-resolver");

const ROOT_CONFIG = join(import.meta.dirname, "../tsconfig.json");

let parent: string;

beforeEach(() => {
  parent = realpathSync(mkdtempSync(join(tmpdir(), "storybook-resolution-")));
});

afterEach(() => {
  rmSync(parent, { recursive: true, force: true });
});

// Storybook finds a story's component with this resolver before it reads the
// component's props. A failure leaves the Docs tables empty without a warning.
it("resolves a story's component in a worktree whose parent tsconfig.json can't be read (#3037)", () => {
  const { config } = parseConfigFileTextToJson(ROOT_CONFIG, readFileSync(ROOT_CONFIG, "utf8"));
  // A main checkout without node_modules, where "$app/tsconfig" doesn't resolve.
  writeFileSync(join(parent, "tsconfig.json"), JSON.stringify({ extends: "$app/tsconfig" }));

  const worktree = join(parent, ".claude/worktrees/example");
  const components = join(worktree, "src/lib/components");
  mkdirSync(components, { recursive: true });
  writeFileSync(
    join(worktree, "tsconfig.json"),
    JSON.stringify({ include: config.include, exclude: config.exclude }),
  );
  const story = join(components, "Example.stories.svelte");
  const component = join(components, "Example.svelte");
  writeFileSync(story, "");
  writeFileSync(component, "");

  // As in @storybook/svelte's resolve-component.ts.
  const resolver = new ResolverFactory({ extensions: [".svelte", ".ts"], tsconfig: "auto" });
  expect(resolver.resolveFileSync(story, "./Example.svelte")).toEqual(
    expect.objectContaining({ path: component }),
  );
});
