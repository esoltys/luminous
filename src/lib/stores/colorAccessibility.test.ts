import { describe, it, expect } from "vitest";
import {
  PREDEFINED_THEMES,
  LUMINOUS_DARK_COLORS,
  LUMINOUS_LIGHT_COLORS,
  withReadableText,
  buildExtractedColors,
  glassAlpha,
  dockGlowOpacity,
  resolveDockGlowColors,
  accentTextColors,
} from "./theme.svelte";
import { ARTWORK_FIXTURES } from "../testing/artworkFixtures";
import {
  checkWcagCompliance,
  pickAccessibleOnColor,
  calculateContrastRatio,
  hexToHsl,
  hexToRgb,
  rgbToHex,
  isLightColor,
  mixHex,
} from "../utils/colorUtils";

describe("PREDEFINED_THEMES", () => {
  it("has dynamic-artwork (Luminous) as the first theme in the list", () => {
    expect(PREDEFINED_THEMES[0].id).toBe("dynamic-artwork");
    expect(PREDEFINED_THEMES[0].name).toBe("Luminous");
  });

  it("does not include the removed Luminous Violet theme", () => {
    expect(PREDEFINED_THEMES.some((t) => t.id === "luminous-violet")).toBe(false);
  });

  it("includes the new System auto-theme", () => {
    expect(PREDEFINED_THEMES.some((t) => t.id === "system")).toBe(true);
  });

  it("still includes Nordic Blue (only Luminous Violet was removed)", () => {
    expect(PREDEFINED_THEMES.some((t) => t.id === "nordic-blue")).toBe(true);
  });
});

const staticThemes = [
  ["Luminous light", LUMINOUS_LIGHT_COLORS],
  ...PREDEFINED_THEMES.filter((t) => t.id !== "dynamic-artwork").map(
    (t) => [t.name, t.colors] as const,
  ),
] as const;

describe.each(staticThemes)("%s palette accessibility", (_scheme, palette) => {
  const surfaces: (keyof typeof palette)[] = ["bg-main", "bg-sidebar", "bg-playerbar"];

  it.each(surfaces)("primary text meets WCAG AA against %s", (surface) => {
    const result = checkWcagCompliance(palette["color-text-primary"], palette[surface]);
    expect(result.wcagAA).toBe(true);
  });

  it.each(surfaces)("secondary text meets WCAG AA against %s", (surface) => {
    const result = checkWcagCompliance(palette["color-text-secondary"], palette[surface]);
    expect(result.wcagAA).toBe(true);
  });
});

describe("accent color contrast against bg-main (WCAG 1.4.11 non-text threshold >= 3:1)", () => {
  it.each(staticThemes)("%s: accent meets >= 3:1 contrast against bg-main", (_name, colors) => {
    const result = checkWcagCompliance(colors["color-accent"], colors["bg-main"]);
    expect(result.ratio).toBeGreaterThanOrEqual(3);
  });
});

describe("border lightness separation against bg-main (>= 12% lightness delta)", () => {
  it.each(staticThemes)(
    "%s: border maintains >= 12% lightness delta against bg-main",
    (_name, colors) => {
      const bgHsl = hexToHsl(colors["bg-main"]);
      const borderHsl = hexToHsl(colors["color-border"]);
      expect(Math.abs(borderHsl.l - bgHsl.l)).toBeGreaterThanOrEqual(0.12);
    },
  );
});

describe("on-accent text contrast (heuristically derived, not hand-picked)", () => {
  const themesWithLiteralAccent = PREDEFINED_THEMES.filter((t) => t.id !== "dynamic-artwork");

  // pickAccessibleOnColor now picks by perceived brightness (YIQ) rather
  // than by whichever of white/black has the marginally higher WCAG ratio
  // — for medium-saturation blues/teals (e.g. the shared Luminous accent,
  // #6f7ea9) the old ratio-only logic picked black because it edged out
  // white 5.2:1 to 4.0:1, but that "win" still read as muddy dark-on-dark
  // on screen. Perceptual brightness gets this right at the cost of the
  // strict 4.5:1 text minimum for those near-boundary colors, so the floor
  // checked here is WCAG 1.4.11's 3:1 non-text/large-text threshold instead.
  it.each(themesWithLiteralAccent.map((t) => [t.name, t.colors["color-accent"]] as const))(
    "%s: picks a text color that clears the 3:1 non-text threshold against its own accent",
    (_name, accent) => {
      const onColor = pickAccessibleOnColor(accent);
      expect(checkWcagCompliance(onColor, accent).ratio).toBeGreaterThanOrEqual(3);
    },
  );

  it.each([
    ["Luminous dark", LUMINOUS_DARK_COLORS["color-accent"]],
    ["Luminous light", LUMINOUS_LIGHT_COLORS["color-accent"]],
  ])(
    "%s: picks a text color that clears the 3:1 non-text threshold against its own accent",
    (_name, accent) => {
      const onColor = pickAccessibleOnColor(accent);
      expect(checkWcagCompliance(onColor, accent).ratio).toBeGreaterThanOrEqual(3);
    },
  );

  it("picks white for a dark accent and black for a light accent", () => {
    expect(pickAccessibleOnColor("#1a1a2e")).toBe("#ffffff");
    expect(pickAccessibleOnColor("#f5f5f5")).toBe("#000000");
  });

  it("picks white (perceived-brightness) rather than black (marginal WCAG-ratio winner) for the shared Luminous accent", () => {
    expect(pickAccessibleOnColor(LUMINOUS_LIGHT_COLORS["color-accent"])).toBe("#ffffff");
  });
});

describe("withReadableText (theme builder)", () => {
  it("swaps light text for dark when the user picks light backgrounds", () => {
    const out = withReadableText({
      ...LUMINOUS_DARK_COLORS,
      "bg-main": "#eee9df",
      "bg-sidebar": "#e5e0d4",
      "bg-playerbar": "#e5e0d4",
    });
    expect(out["color-text-primary"]).toBe(LUMINOUS_LIGHT_COLORS["color-text-primary"]);
    expect(out["color-text-secondary"]).toBe(LUMINOUS_LIGHT_COLORS["color-text-secondary"]);
  });

  it("swaps dark text for light when the user picks dark backgrounds", () => {
    const out = withReadableText({
      ...LUMINOUS_LIGHT_COLORS,
      "bg-main": "#101010",
      "bg-sidebar": "#181818",
      "bg-playerbar": "#181818",
    });
    expect(out["color-text-primary"]).toBe(LUMINOUS_DARK_COLORS["color-text-primary"]);
  });

  it("leaves already-readable text colours untouched", () => {
    const colors = { ...LUMINOUS_DARK_COLORS, "color-text-primary": "#ffffff" };
    expect(withReadableText(colors)).toBe(colors);
  });

  it("ignores half-typed hex values", () => {
    const colors = { ...LUMINOUS_DARK_COLORS, "bg-main": "#ee" };
    expect(withReadableText(colors)).toBe(colors);
  });
});

describe.each(ARTWORK_FIXTURES.map((f) => [f.name, f] as const))(
  "%s artwork fixture accent text",
  (_name, fixture) => {
    const extracted = buildExtractedColors(fixture.counts);
    const { accentText, accentTextHover } = accentTextColors(
      extracted.accent,
      extracted.accentHover,
      { main: extracted.primary, sidebar: extracted.sidebar, playerbar: extracted.playerbar },
    );
    // Every surface accent text is drawn on: the three themselves and the
    // strongest accent tint (20%) over each (#2645).
    const backgrounds = [extracted.primary, extracted.sidebar, extracted.playerbar].flatMap(
      (bg) => [bg, mixHex(bg, extracted.accent, 0.2)],
    );

    it("keeps accent text at or above 4.5:1 on every surface and accent tint", () => {
      for (const bg of backgrounds) {
        expect(calculateContrastRatio(accentText, bg), bg).toBeGreaterThanOrEqual(4.5);
      }
    });

    it("keeps hovered accent text at or above 4.5:1 on every surface and accent tint", () => {
      for (const bg of backgrounds) {
        expect(calculateContrastRatio(accentTextHover, bg), bg).toBeGreaterThanOrEqual(4.5);
      }
    });
  },
);

describe("monochromatic album cover contrast invariants (#1730)", () => {
  it("enforces WCAG 2.1 SC 1.4.11 non-text contrast (>= 3:1) for monochromatic teal art (Radical Optimism)", () => {
    // Dua Lipa - Radical Optimism oceanic teal (#397077)
    const tealCounts = [{ r: 57, g: 112, b: 119, count: 1000 }];
    const extracted = buildExtractedColors(tealCounts);

    // Accent must meet >= 3:1 non-text contrast against primary canvas background
    const accentContrast = calculateContrastRatio(extracted.accent, extracted.primary);
    expect(accentContrast).toBeGreaterThanOrEqual(3.0);

    // Border must maintain >= 12% lightness separation from primary canvas
    const primHsl = hexToHsl(extracted.primary);
    const borderHsl = hexToHsl(extracted.border);
    expect(Math.abs(borderHsl.l - primHsl.l)).toBeGreaterThanOrEqual(0.12);

    // On-accent contrast text must be legible
    const onAccent = pickAccessibleOnColor(extracted.accent);
    expect(calculateContrastRatio(onAccent, extracted.accent)).toBeGreaterThanOrEqual(3.0);
  });

  it("enforces non-text contrast and border separation for light monochromatic art", () => {
    // Light pastel mint/teal (#c8e6c9)
    const lightCounts = [{ r: 200, g: 230, b: 201, count: 1000 }];
    const extracted = buildExtractedColors(lightCounts);

    expect(extracted.isLight).toBe(true);
    const accentContrast = calculateContrastRatio(extracted.accent, extracted.primary);
    expect(accentContrast).toBeGreaterThanOrEqual(3.0);

    const primHsl = hexToHsl(extracted.primary);
    const borderHsl = hexToHsl(extracted.border);
    expect(Math.abs(borderHsl.l - primHsl.l)).toBeGreaterThanOrEqual(0.12);
  });
});

describe("PlayDock text contrast over translucent artwork glow (#2046)", () => {
  const composite = (fgHex: string, fgAlpha: number, bgHex: string): string => {
    const fg = hexToRgb(fgHex);
    const bg = hexToRgb(bgHex);
    return rgbToHex(
      Math.round(fg.r * fgAlpha + bg.r * (1 - fgAlpha)),
      Math.round(fg.g * fgAlpha + bg.g * (1 - fgAlpha)),
      Math.round(fg.b * fgAlpha + bg.b * (1 - fgAlpha)),
    );
  };

  it.each(staticThemes)(
    "%s: primary and secondary dock text clear WCAG AA (>= 4.5:1) over worst-case clamped glow",
    (_name, palette) => {
      const isDark = !isLightColor(palette["bg-main"]);
      // Feed extreme artwork colors (pure white & pure black) through resolveDockGlowColors
      // to verify its lightness clamping protects dock text contrast.
      const [worstCaseGlow] = resolveDockGlowColors(null, isDark ? "#ffffff" : "#000000", isDark);
      const backdrop = composite(worstCaseGlow, dockGlowOpacity(isDark), palette["bg-main"]);
      const effectiveDockBg = composite(palette["bg-playerbar"], glassAlpha(isDark), backdrop);

      expect(checkWcagCompliance(palette["color-text-primary"], effectiveDockBg).wcagAA).toBe(true);
      expect(checkWcagCompliance(palette["color-text-secondary"], effectiveDockBg).wcagAA).toBe(
        true,
      );
    },
  );
});
