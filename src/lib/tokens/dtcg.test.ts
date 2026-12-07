import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { readTokens, TOKENS } from "./dtcg";
import { renderTokensCss } from "../../../scripts/generate-tokens";
import {
  ACCENT_TEXT_MIN_CONTRAST,
  accentTextColors,
  LUMINOUS_DARK_COLORS,
  NON_TEXT_MIN_CONTRAST,
} from "../stores/theme.svelte";
import { calculateContrastRatio, pickAccessibleOnColor } from "../utils/colorUtils";

const color = (hex: string, components: number[]) => ({ colorSpace: "srgb", components, hex });

describe("readTokens", () => {
  it("flattens groups in file order, inheriting the group's $type", () => {
    const tokens = readTokens({
      breakpoint: { $type: "dimension", xs: { $value: { value: 420, unit: "px" } } },
      motion: { slow: { $type: "duration", $value: { value: 1.2, unit: "s" } } },
    });
    expect(tokens.map((t) => [t.path, t.group, t.type, t.css, t.themeVar])).toEqual([
      ["breakpoint.xs", "breakpoint", "dimension", "420px", "--breakpoint-xs"],
      ["motion.slow", "motion", "duration", "1.2s", undefined],
    ]);
  });

  it("quotes named font families but not generic ones or vendor keywords", () => {
    const [font] = readTokens({
      font: {
        $type: "fontFamily",
        heading: { $value: ["Fira Sans", "system-ui", "-apple-system", "sans-serif"] },
      },
    });
    expect(font.css).toBe('"Fira Sans", system-ui, -apple-system, sans-serif');
  });

  it("reads the Luminous extension: runtime variable and contract", () => {
    const [accent] = readTokens({
      color: {
        $type: "color",
        accent: {
          $value: color("#000000", [0, 0, 0]),
          $extensions: {
            "dev.esoltys.luminous": {
              cssVar: "--color-accent",
              runtime: true,
              contract: { minContrast: 3, against: "color.main" },
            },
          },
        },
        main: { $value: color("#ffffff", [1, 1, 1]) },
      },
    });
    expect(accent).toMatchObject({
      cssVar: "--color-accent",
      runtime: true,
      contract: { minContrast: 3, against: "color.main" },
      themeVar: "--color-accent",
    });
  });

  it("rejects a token with no $type", () => {
    expect(() => readTokens({ size: { $value: { value: 1, unit: "px" } } })).toThrow(/no \$type/);
  });

  it("rejects an unsupported $type", () => {
    expect(() => readTokens({ n: { $type: "number", $value: 1 } })).toThrow(/unsupported/);
  });

  it("rejects a runtime token with no variable to rewrite", () => {
    const ext = { "dev.esoltys.luminous": { runtime: true } };
    expect(() =>
      readTokens({ c: { $type: "color", $value: color("#000000", [0, 0, 0]), $extensions: ext } }),
    ).toThrow(/needs a cssVar/);
  });

  it("rejects a contract measured against a token that doesn't exist", () => {
    const ext = { "dev.esoltys.luminous": { contract: { minContrast: 3, against: "color.nope" } } };
    expect(() =>
      readTokens({ c: { $type: "color", $value: color("#000000", [0, 0, 0]), $extensions: ext } }),
    ).toThrow(/unknown token color.nope/);
  });

  it("rejects a colour whose components and hex disagree", () => {
    expect(() =>
      readTokens({ c: { $type: "color", $value: color("#ffffff", [0, 0, 0]) } }),
    ).toThrow(/disagree/);
  });
});

describe("Luminous design tokens", () => {
  const byVar = (cssVar: string) => TOKENS.find((t) => t.cssVar === cssVar);

  it("records the contrast contracts ThemeStore enforces", () => {
    const contracts = Object.fromEntries(
      TOKENS.filter((t) => t.contract).map((t) => [t.path, t.contract]),
    );
    const onMain = (minContrast: number) => ({ minContrast, against: "color.brand.main" });
    expect(contracts).toEqual({
      "color.brand.accent": onMain(NON_TEXT_MIN_CONTRAST),
      "color.brand.accent-text": onMain(ACCENT_TEXT_MIN_CONTRAST),
      "color.brand.accent-text-hover": onMain(ACCENT_TEXT_MIN_CONTRAST),
    });
  });

  it("meets its own contracts at first paint", () => {
    for (const token of TOKENS.filter((t) => t.contract)) {
      const against = TOKENS.find((t) => t.path === token.contract!.against)!;
      expect(calculateContrastRatio(token.css, against.css), token.path).toBeGreaterThanOrEqual(
        token.contract!.minContrast,
      );
    }
  });

  // First paint is the default (Luminous, dark) theme, so nothing changes
  // when ThemeStore takes over.
  it("paints the default dark theme first", () => {
    for (const [key, hex] of Object.entries(LUMINOUS_DARK_COLORS)) {
      expect(byVar(`--${key}`)?.css, key).toBe(hex);
    }
    const { accentText, accentTextHover } = accentTextColors(
      LUMINOUS_DARK_COLORS["color-accent"],
      LUMINOUS_DARK_COLORS["color-accent-hover"],
      {
        main: LUMINOUS_DARK_COLORS["bg-main"],
        sidebar: LUMINOUS_DARK_COLORS["bg-sidebar"],
        playerbar: LUMINOUS_DARK_COLORS["bg-playerbar"],
      },
    );
    expect(byVar("--color-accent-text")?.css).toBe(accentText);
    expect(byVar("--color-accent-text-hover")?.css).toBe(accentTextHover);
    expect(byVar("--color-accent-contrast")?.css).toBe(
      pickAccessibleOnColor(LUMINOUS_DARK_COLORS["color-accent"]),
    );
  });

  it("registers every runtime colour so theme changes can morph it", () => {
    // Morphing needs both the registration (generated) and an entry in the
    // hand-written transition list in app.css.
    const css = renderTokensCss(TOKENS);
    const appCss = readFileSync(resolve(__dirname, "../../app.css"), "utf-8");
    for (const token of TOKENS.filter((t) => t.runtime)) {
      expect(css).toContain(`@property ${token.cssVar} {`);
      expect(appCss, token.cssVar).toContain(`${token.cssVar} var(--theme-morph-duration) ease`);
    }
  });

  it("aliases each theme token to its variable, or gives it the fixed value", () => {
    const css = renderTokensCss(TOKENS);
    for (const token of TOKENS.filter((t) => t.themeVar)) {
      const value = token.cssVar ? `var(${token.cssVar})` : token.css;
      expect(css).toContain(`${token.themeVar}: ${value};`);
    }
  });
});
