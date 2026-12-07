import { addons } from "storybook/manager-api";
import { create, type ThemeVars } from "storybook/theming";
import pkg from "../package.json";

type ColorScheme = "light" | "dark";

interface ManagerPalette {
  bg: string;
  surface: string;
  surfaceCode: string;
  surfaceButton: string;
  borderSubtle: string;
  border: string;
  text: string;
  textInverse: string;
  textMuted: string;
  link: string;
  linkHover: string;
}

const BRAND_COLOR = "#4f5bd5";
const CARD_RADIUS = 12;
const DISPLAY_FONT = '"Expose", "Fira Sans", system-ui, sans-serif';
const BODY_FONT = '"Fira Sans", system-ui, sans-serif';

// Matches the landing page palette in esoltys.github.io/luminous/styles.css.
const PALETTE: Record<ColorScheme, ManagerPalette> = {
  light: {
    bg: "#f5f6fb",
    surface: "#e8eaf4",
    surfaceCode: "#dcdfee",
    surfaceButton: "#e8eaf4",
    borderSubtle: "#e0e2ef",
    border: "#c9cce0",
    text: "#17182b",
    textInverse: "#ffffff",
    textMuted: "#4d5069",
    link: "#3a45b0",
    linkHover: "#232c85",
  },
  dark: {
    bg: "#0e0f1e",
    surface: "#181a30",
    surfaceCode: "#24274a",
    surfaceButton: "#1f2240",
    borderSubtle: "#1f2240",
    border: "#2f3360",
    text: "#eef0fa",
    textInverse: "#0e0f1e",
    textMuted: "#b0b3cb",
    link: "#9ba4ff",
    linkHover: "#c3c9ff",
  },
};

function buildBrandTitle(version: string, p: ManagerPalette): string {
  // Relative asset path works on both localhost and /luminous/storybook/.
  // Version badge is aria-hidden so the brand link's accessible name stays "Luminous Music Player".
  return `
    <span style="display:flex;align-items:center;gap:10px;min-width:0;max-width:100%;color:${p.text};">
      <img
        src="./assets/luminous-mark.svg"
        alt=""
        width="30"
        height="30"
        style="flex-shrink:0;display:block;"
      />
      <span style="display:flex;flex-wrap:wrap;align-items:baseline;gap:2px 8px;min-width:0;">
        <span style="font-family:${DISPLAY_FONT};font-size:19px;font-weight:700;letter-spacing:-0.01em;line-height:1.15;color:${p.text};">
          Luminous Music Player
        </span>
        <span aria-hidden="true" style="font-family:${BODY_FONT};font-size:11px;font-weight:500;line-height:1.2;color:${p.textMuted};">
          v${version}
        </span>
      </span>
    </span>
  `.trim();
}

function buildManagerTheme(scheme: ColorScheme, version: string): ThemeVars {
  const p = PALETTE[scheme];
  return create({
    base: scheme,
    colorPrimary: BRAND_COLOR,
    colorSecondary: p.link,
    appBg: p.bg,
    appContentBg: p.bg,
    appHoverBg: p.surface,
    appPreviewBg: p.surface,
    appBorderColor: p.border,
    appBorderRadius: CARD_RADIUS,
    fontBase: BODY_FONT,
    textColor: p.text,
    textInverseColor: p.textInverse,
    textMutedColor: p.textMuted,
    barTextColor: p.textMuted,
    barHoverColor: p.linkHover,
    barSelectedColor: p.link,
    barBg: p.surface,
    buttonBg: p.surfaceButton,
    buttonBorder: p.border,
    booleanBg: p.borderSubtle,
    booleanSelectedBg: p.surfaceCode,
    inputBg: p.bg,
    inputBorder: p.border,
    inputTextColor: p.text,
    brandTitle: buildBrandTitle(version, p),
    brandUrl: "https://esoltys.dev/luminous/",
    brandTarget: "_self",
  });
}

const mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");

function applySystemTheme(isDark: boolean) {
  addons.setConfig({
    theme: buildManagerTheme(isDark ? "dark" : "light", pkg.version),
  });
}

applySystemTheme(mediaQuery.matches);
mediaQuery.addEventListener("change", (event) => applySystemTheme(event.matches));
