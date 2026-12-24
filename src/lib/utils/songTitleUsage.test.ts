import { describe, expect, it } from "vitest";

const sources = import.meta.glob("/src/{lib,routes}/**/*.{ts,svelte}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** `songTitle.ts` words the fallback; `i18n.svelte.ts` pushes it to the backend. */
const OWNERS = ["/src/lib/utils/songTitle.ts", "/src/lib/stores/i18n.svelte.ts"];

describe("untitled songs", () => {
  it("are named through songDisplayTitle, which tries the filename first", () => {
    const offenders = Object.entries(sources)
      .filter(([file]) => !/\.(test|spec|stories)\.|\/i18n\//.test(file) && !OWNERS.includes(file))
      .filter(([, text]) => text.includes('"collection.unknownSong"'))
      .map(([file]) => file);
    expect(Object.keys(sources).length).toBeGreaterThan(100);
    expect(offenders).toEqual([]);
  });
});
