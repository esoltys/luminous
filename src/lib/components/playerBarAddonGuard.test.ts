import { describe, it, expect } from "vitest";
import source from "./PlayerBar.svelte?raw";
import appShell from "./AppShell.svelte?raw";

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

describe("playbar add-on overlay when the immersive dock hides (#3449)", () => {
  it("is moved up by the dock's drop, so its figures stay on screen", () => {
    // jsdom lays nothing out, so this holds the rule itself to the drop it undoes.
    expect(appShell).toContain("bottom: calc(-1 * var(--immersive-dock-drop));");
    expect(appShell).toMatch(
      /immersive-dock-hidden :global\(\[data-addon-slot="playbar"\]\) \{\s*bottom: calc\(var\(--immersive-dock-drop\)/,
    );
  });
});
