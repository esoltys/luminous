import { describe, expect, it } from "vitest";
import { PREDEFINED_THEMES } from "../src/lib/stores/theme.svelte";
import { ARTWORK_FIXTURES } from "../src/lib/testing/artworkFixtures";
import { A11Y_APPEARANCES, A11Y_DEFAULT_PROJECTS } from "../.storybook/a11yMatrix";

// .storybook/a11yMatrix.ts lists theme ids by hand (the Vitest config can't
// import the theme store), so a new theme must be added there too.
describe("a11y theme matrix", () => {
  it("covers every Theme toolbar value", () => {
    const toolbarValues = PREDEFINED_THEMES.flatMap((t) =>
      t.id === "system" ? ["system-light", "system-dark"] : [t.id],
    );
    const covered = new Set(A11Y_APPEARANCES.map((a) => a.theme));
    expect([...covered].sort()).toEqual([...toolbarValues].sort());
  });

  it("names real artwork fixtures, only with the Luminous theme", () => {
    const fixtureIds = ARTWORK_FIXTURES.map((f) => f.id);
    for (const a of A11Y_APPEARANCES.filter((a) => a.artwork)) {
      expect(a.theme).toBe("dynamic-artwork");
      expect(fixtureIds).toContain(a.artwork);
    }
  });

  it("has unique project names and default projects that exist", () => {
    const names = A11Y_APPEARANCES.map((a) => a.name);
    expect(new Set(names).size).toBe(names.length);
    for (const name of A11Y_DEFAULT_PROJECTS) expect(names).toContain(name);
  });
});
