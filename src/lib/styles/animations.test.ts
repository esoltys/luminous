import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { REDUCED_MOTION_ATTRIBUTE } from "../utils/motion";

// Read from disk: Vitest stubs out CSS imports, `?raw` included.
const css = readFileSync(resolve(__dirname, "animations.css"), "utf-8");

const MEDIA = "@media (prefers-reduced-motion: reduce)";
const TWIN_PREFIX = `:root[${REDUCED_MOTION_ATTRIBUTE}="reduce"] `;

const squash = (text: string) => text.replace(/\s+/g, " ").trim();

/** `selector { declarations }` rules in a CSS fragment with no nested blocks. */
function rulesIn(fragment: string): { selectors: string[]; body: string }[] {
  return [...fragment.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    selectors: m[1].split(",").map(squash),
    body: squash(m[2]),
  }));
}

/** Splits the stylesheet into the bodies of its reduced-motion media blocks and the rest. */
function splitMediaBlocks(source: string): { media: string[]; rest: string } {
  const media: string[] = [];
  let rest = "";
  let cursor = 0;
  for (let start = source.indexOf(MEDIA); start !== -1; start = source.indexOf(MEDIA, cursor)) {
    rest += source.slice(cursor, start);
    const open = source.indexOf("{", start);
    let depth = 1;
    let i = open + 1;
    for (; depth > 0; i++) {
      if (source[i] === "{") depth++;
      else if (source[i] === "}") depth--;
    }
    media.push(source.slice(open + 1, i - 1));
    cursor = i;
  }
  return { media, rest: rest + source.slice(cursor) };
}

describe("animations.css reduced-motion twins", () => {
  const { media, rest } = splitMediaBlocks(css.replace(/\/\*[\s\S]*?\*\//g, ""));
  const key = (rule: { selectors: string[]; body: string }) =>
    `${rule.selectors.join(", ")} { ${rule.body} }`;

  const mediaRules = media.flatMap(rulesIn).map(key);
  const twinRules = rulesIn(rest)
    .filter((rule) => rule.selectors.every((s) => s.startsWith(TWIN_PREFIX)))
    .map((rule) =>
      key({ ...rule, selectors: rule.selectors.map((s) => s.slice(TWIN_PREFIX.length)) }),
    );

  it("has reduced-motion media rules to mirror", () => {
    expect(mediaRules.length).toBeGreaterThan(0);
  });

  it("mirrors every media-query rule under the root attribute, and nothing else", () => {
    expect(twinRules).toEqual(mediaRules);
  });
});
