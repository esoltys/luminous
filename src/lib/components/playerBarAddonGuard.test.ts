import { describe, it, expect } from "vitest";
import source from "./PlayerBar.svelte?raw";

describe("PlayerBar add-on overlay mount", () => {
  it("mounts the generic overlay without naming any add-on", () => {
    expect(source).toContain("<AddonOverlay");
    expect(source).not.toMatch(/mothman/i);
    expect(source).not.toMatch(/activeThemeId\s*===/);
  });

  it("mounts the playbar overlay outside footer.glass-surface (#2819)", () => {
    const addonIdx = source.indexOf("<AddonOverlay");
    const footerIdx = source.indexOf("<footer");
    expect(addonIdx).toBeGreaterThan(-1);
    expect(footerIdx).toBeGreaterThan(-1);
    expect(addonIdx).toBeLessThan(footerIdx);
  });
});
