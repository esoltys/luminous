// @vitest-environment node
import { expect, it, onTestFinished } from "vitest";
import { copyFileSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

// The copy Storybook itself uses. Its own wrapper (storybook/internal/common)
// can't be imported here: Vitest selects browser builds, and the parser it also
// loads has none installed.
const { ResolverFactory } = createRequire(
  createRequire(import.meta.url).resolve("storybook/package.json"),
)("oxc-resolver");

// Storybook finds a story's component with this resolver before it reads the
// component's props. A failure leaves the Docs tables empty without a warning.
it("resolves a story's component in a worktree whose parent tsconfig.json can't be read (#3037)", () => {
  const mainCheckout = realpathSync(mkdtempSync(join(tmpdir(), "storybook-resolution-")));
  onTestFinished(() => rmSync(mainCheckout, { recursive: true, force: true }));
  const worktree = join(mainCheckout, ".claude/worktrees/example");
  const components = join(worktree, "src/lib/components");
  mkdirSync(components, { recursive: true });

  // Both use the real config, but only the worktree has the installed package
  // that it extends.
  const config = join(import.meta.dirname, "../tsconfig.json");
  copyFileSync(config, join(mainCheckout, "tsconfig.json"));
  copyFileSync(config, join(worktree, "tsconfig.json"));
  mkdirSync(join(worktree, "node_modules/$app"), { recursive: true });
  writeFileSync(join(worktree, "node_modules/$app/tsconfig.json"), "{}");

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
