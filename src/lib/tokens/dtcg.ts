/**
 * Reads Luminous's W3C Design Tokens (DTCG 2025.10) file into flat, CSS-ready
 * tokens. The only code that knows the DTCG format: the stylesheet generator
 * (scripts/generate-tokens.ts), the Storybook Tokens page and the tests all go
 * through `readTokens`, so a change to the file's shape is made here once.
 */
import tokenFile from "./luminous.tokens.json";

/** `$extensions` namespace for what DTCG has no field for. */
const LUMINOUS_EXTENSION = "dev.esoltys.luminous";

/**
 * Token groups that are Tailwind theme namespaces: their tokens go in the
 * generated `@theme` block (and so get utilities, e.g. `bg-brand-main`).
 */
const THEME_GROUPS = new Set(["breakpoint", "font", "color"]);

/** CSS generic font families and vendor keywords, which must not be quoted. */
const UNQUOTED_FONT = /^(?:-|serif$|sans-serif$|monospace$|cursive$|fantasy$|system-ui$|ui-)/;

type TokenType = "color" | "dimension" | "fontFamily" | "duration";

/** A minimum contrast ratio a runtime colour keeps against another token. */
interface ContrastContract {
  minContrast: number;
  /** Dot path of the token it is measured against, e.g. `color.brand.main`. */
  against: string;
}

export interface DesignToken {
  /** Dot path in the token file, e.g. `color.brand.accent-text`. */
  path: string;
  /** The top-level group the token sits in, e.g. `color` or `breakpoint`. */
  group: string;
  type: TokenType;
  /** The value as CSS: `#707add`, `420px`, `1.2s`, a font-family list. */
  css: string;
  description?: string;
  /**
   * The custom property that holds the live value, when the token isn't a
   * plain constant: the generator writes `css` there as its first-paint
   * value and the theme token aliases it, e.g. `--bg-main`.
   */
  cssVar?: string;
  /** ThemeStore rewrites `cssVar` whenever the theme changes. */
  runtime: boolean;
  /** Recorded here; enforced by ThemeStore.applyActiveTheme(). */
  contract?: ContrastContract;
  /** The Tailwind `@theme` variable, e.g. `--color-brand-main`; absent outside theme namespaces. */
  themeVar?: string;
}

interface RawToken {
  $value: unknown;
  $type?: TokenType;
  $description?: string;
  $extensions?: Record<string, { cssVar?: string; runtime?: boolean; contract?: ContrastContract }>;
}

function isToken(node: object): node is RawToken {
  return "$value" in node;
}

function toCss(type: TokenType, value: unknown, path: string): string {
  switch (type) {
    case "color": {
      const { colorSpace, components, hex } = value as {
        colorSpace: string;
        components: number[];
        hex: string;
      };
      const fromComponents = `#${components
        .map((c) =>
          Math.round(c * 255)
            .toString(16)
            .padStart(2, "0"),
        )
        .join("")}`;
      if (colorSpace !== "srgb" || fromComponents !== hex.toLowerCase()) {
        throw new Error(`${path}: srgb components ${fromComponents} disagree with hex ${hex}`);
      }
      return hex.toLowerCase();
    }
    case "dimension":
    case "duration": {
      const { value: n, unit } = value as { value: number; unit: string };
      return `${n}${unit}`;
    }
    case "fontFamily":
      return (value as string[])
        .map((family) => (UNQUOTED_FONT.test(family) ? family : `"${family}"`))
        .join(", ");
    default:
      throw new Error(`${path}: unsupported $type "${String(type)}"`);
  }
}

/**
 * Flattens a DTCG token file into its tokens, in file order. A group's
 * `$type` applies to the tokens under it. Throws on a file that would paint
 * something other than it says, so a bad edit fails the build: a token with
 * no or an unsupported type, a colour whose components and hex disagree, a
 * runtime token with no variable to rewrite, or a contract measured against a
 * token that doesn't exist.
 */
export function readTokens(file: object): DesignToken[] {
  const tokens: DesignToken[] = [];
  const visit = (node: object, path: string[], inheritedType?: TokenType) => {
    const groupType = ("$type" in node ? node.$type : inheritedType) as TokenType | undefined;
    if (isToken(node)) {
      const dotted = path.join(".");
      if (!groupType) throw new Error(`${dotted}: no $type on the token or its groups`);
      const ext = node.$extensions?.[LUMINOUS_EXTENSION] ?? {};
      if (ext.runtime && !ext.cssVar) throw new Error(`${dotted}: a runtime token needs a cssVar`);
      tokens.push({
        path: dotted,
        group: path[0],
        type: groupType,
        css: toCss(groupType, node.$value, dotted),
        description: node.$description,
        cssVar: ext.cssVar,
        runtime: ext.runtime ?? false,
        contract: ext.contract,
        themeVar: THEME_GROUPS.has(path[0]) ? `--${path.join("-")}` : undefined,
      });
      return;
    }
    for (const [key, child] of Object.entries(node)) {
      if (!key.startsWith("$") && child && typeof child === "object") {
        visit(child, [...path, key], groupType);
      }
    }
  };
  visit(file, []);
  const paths = new Set(tokens.map((t) => t.path));
  for (const t of tokens) {
    if (t.contract && !paths.has(t.contract.against)) {
      throw new Error(
        `${t.path}: contract is measured against unknown token ${t.contract.against}`,
      );
    }
  }
  return tokens;
}

/** Luminous's tokens, from src/lib/tokens/luminous.tokens.json. */
export const TOKENS: readonly DesignToken[] = readTokens(tokenFile);
