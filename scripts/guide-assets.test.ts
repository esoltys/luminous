// @vitest-environment node
import { describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { USER_GUIDE_DIR, referencedAssets } from "./guide-assets.ts";

describe("user guide assets", () => {
  const refs = referencedAssets();

  it("references WebP copies, not the PNG captures", () => {
    expect(refs.length).toBeGreaterThan(0);
    expect(refs.filter((r) => r.endsWith(".png"))).toEqual([]);
  });

  it("has every referenced asset committed", () => {
    expect(refs.filter((r) => !fs.existsSync(path.join(USER_GUIDE_DIR, r)))).toEqual([]);
  });
});
