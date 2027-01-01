// Social share card builder (#97). The card is composed as a single SVG
// string — the same layered-ellipse gradient used by the immersive view for
// the background, with an <foreignObject> overlay for the actual HTML/CSS
// content (cover art, title, metadata, track list) — then rasterized to a
// PNG by loading that SVG into an <img> and drawing it onto a canvas. This
// avoids pulling in a DOM-to-image dependency: the whole card only ever
// exists as markup we generate, never a live component tree we'd need to
// snapshot.

import { generateEllipseGradientSvg } from "./ellipseGradient";
import { computeMosaicLayout } from "./mosaicLayout";
import { clampForContrast } from "./colorUtils";

export type ShareAspectRatio = "1:1" | "9:16" | "16:9" | "4:3" | "3:4";

export const SHARE_ASPECT_RATIOS: { id: ShareAspectRatio; width: number; height: number }[] = [
  { id: "1:1", width: 1080, height: 1080 },
  { id: "9:16", width: 1080, height: 1920 },
  { id: "16:9", width: 1920, height: 1080 },
  { id: "4:3", width: 1440, height: 1080 },
  { id: "3:4", width: 1080, height: 1440 },
];

export type ShareCardTheme = "light" | "dark";

export interface ShareCardTrack {
  number?: number | null;
  title: string;
  /** Shown as "Title — Secondary" (e.g. an artist on a Top Songs stats
   * card, where rows span multiple artists) — matches the "Label —
   * Secondary" convention already used by the stats card's own rows. Album
   * and playlist cards omit it (albums have one artist; playlists list
   * artists directly). */
  secondary?: string | null;
  /** 0-100 share of the list's leader; draws the proportional bar behind the
   * row (#1475). Omit for lists with no ranking metric (albums, playlists). */
  percent?: number | null;
}

export interface ShareCardOptions {
  aspectRatio: ShareAspectRatio;
  theme: ShareCardTheme;
  seed: string;
  backgroundColors?: string[];
  primaryColor?: string;
  coverDataUri: ShareCoverImage | null;
  /** Up to 5 cover data URIs, front-to-back, rendered as a CoverMosaic
   * grid on horizontal cards (or a fanned stack of up to 4 on portrait cards)
   * instead of the single `coverDataUri` image — used for playlist and stats
   * cards, where a single cover would misrepresent a multi-artist/multi-album mix.
   * Ignored when it has fewer than 2 entries; falls back to `coverDataUri`. */
  coverStackDataUris?: (ShareCoverImage | null)[] | null;
  title: string;
  /** Base64 data URI of a logo drawn in place of the title text (e.g. an artist's
   * band logo). `title` stays the accessible name; omit to render the title as text. */
  titleLogoDataUri?: string | null;
  subtitle: string;
  metadataLine: string;
  tracks?: ShareCardTrack[];
  includeTrackList: boolean;
}

/** What every card's outer frame is drawn from: size, theme and the background's colour source. */
interface CardFrame {
  width: number;
  height: number;
  theme: ShareCardTheme;
  seed: string;
  backgroundColors?: string[];
  primaryColor?: string;
}

/**
 * Root style for a card's content div; every card lays out inside this padded flex column.
 * Content drawn inside an SVG image sees only fonts declared in the image, not the app's
 * stylesheets, so card text renders in the first installed system font of this stack.
 */
function cardRootStyle(pad: number): string {
  return `position:relative;width:100%;height:100%;overflow:hidden;display:flex;flex-direction:column;align-items:center;justify-content:center;padding:${pad}px;box-sizing:border-box;font-family:'Fira Sans','Inter','Segoe UI',system-ui,sans-serif;`;
}

/**
 * The frame shared by every card: a base fill, the seeded ellipse gradient at 30%, a
 * theme scrim darkening (dark) or brightening (light) towards the bottom, and `contentHtml`
 * in a full-size foreignObject. `contentHtml` must be one XHTML element.
 */
function cardFrameSvg(frame: CardFrame, contentHtml: string): string {
  const { width, height } = frame;
  // "Dark" means the card itself reads dark (a darkening scrim, light text);
  // "light" means the card reads light (a brightening scrim, dark text) —
  // the opposite pairing looked backwards against the sun/moon icons.
  const isDark = frame.theme === "dark";
  const scrimFrom = isDark ? "rgba(0,0,0,0)" : "rgba(255,255,255,0)";
  const scrimTo = isDark ? "rgba(0,0,0,0.55)" : "rgba(255,255,255,0.55)";
  // A light cover's primary colour (e.g. #dfdfdf for a greyscale photo) would put the dark
  // card's white text on light grey, so it's darkened, hue kept, to 12:1 against that text.
  // The cover-coloured gradient over it at 30% lifts it again; measured worst case (a white
  // cover) still composites to ~5:1, above the 4.5:1 text minimum, where 7:1 fell to 3.6:1.
  const baseBg = isDark
    ? clampForContrast(frame.primaryColor ?? "#0a0b0e", cardTextColors("dark").primary, 12)
    : "#ffffff";
  const background = generateEllipseGradientSvg({
    colors: frame.backgroundColors,
    seed: frame.seed,
  });
  // Strip the outer <svg ...> wrapper so it can be inlined as this card's own background layer.
  const backgroundInner = background.replace(/^<svg[^>]*>/, "").replace(/<\/svg>$/, "");
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">` +
    `<rect x="0" y="0" width="${width}" height="${height}" fill="${baseBg}"/>` +
    `<svg x="0" y="0" width="${width}" height="${height}" viewBox="0 0 600 600" preserveAspectRatio="xMidYMid slice" opacity="0.30">${backgroundInner}</svg>` +
    `<defs><linearGradient id="scrim" x1="0" y1="0" x2="0" y2="1">` +
    `<stop offset="0%" stop-color="${scrimFrom}"/>` +
    `<stop offset="100%" stop-color="${scrimTo}"/>` +
    `</linearGradient></defs>` +
    `<rect x="0" y="0" width="${width}" height="${height}" fill="url(#scrim)"/>` +
    `<foreignObject x="0" y="0" width="${width}" height="${height}">${contentHtml}</foreignObject>` +
    `</svg>`
  );
}

/** Text colours shared by every card, for its theme. */
function cardTextColors(theme: ShareCardTheme) {
  const isDark = theme === "dark";
  return {
    primary: isDark ? "#f5f6f8" : "#0b0c0f",
    secondary: isDark ? "rgba(245,246,248,0.78)" : "rgba(11,12,15,0.72)",
    tertiary: isDark ? "rgba(245,246,248,0.55)" : "rgba(11,12,15,0.5)",
  };
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Row background drawing a proportional bar (a hard-stop gradient, so it needs no layering). */
function rowBarStyle(percent: number | null | undefined, isDark: boolean): string {
  if (percent == null) return "";
  const color = isDark ? "rgba(255,255,255,0.16)" : "rgba(0,0,0,0.12)";
  const p = Math.round(Math.min(100, Math.max(0, percent)) * 10) / 10;
  return `background:linear-gradient(90deg,${color} ${p}%,transparent ${p}%);border-radius:6px;padding-left:10px;padding-right:10px;`;
}

/** Secondary text (an artist) is drawn on its own line at this fraction of the row's font size. */
const SECONDARY_FONT_SCALE = 0.85;
const ROW_LINE_HEIGHT = 1.3;
/**
 * Tuning for a track list whose rows carry an artist line (about twice as tall as plain rows):
 * smaller text, a taller list box, a lower floor for the portrait mosaic, and more slack in the
 * text-height estimate, so the card stays inside its frame.
 */
const TWO_LINE_LIST = {
  rowFontScale: 0.85,
  maxHeightScale: 1.3,
  portraitMosaicFloor: 0.4,
  textHeightSlack: 1.2,
};
const ONE_LINE_LIST = {
  rowFontScale: 1,
  maxHeightScale: 1,
  portraitMosaicFloor: 0.8,
  textHeightSlack: 1.06,
};
/** A title logo may be this many title-text heights tall: logos are wide marks, so they get more room than two text lines. */
const LOGO_HEIGHT_IN_TITLES = 2.4;
const ELLIPSIS_STYLE = "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;";

/**
 * A row's label, with its secondary text (e.g. the artist) on a second line so a
 * long title can't push it out of the row. Each line is ellipsized on its own.
 * Rows without a secondary stay a single line.
 */
function rowLabelHtml(
  label: string,
  secondary: string | null | undefined,
  fontSize: number,
): string {
  const second = secondary
    ? `<div style="${ELLIPSIS_STYLE}font-size:${Math.round(fontSize * SECONDARY_FONT_SCALE)}px;opacity:0.65;">${escapeHtml(secondary)}</div>`
    : "";
  return `<div style="min-width:0;flex:1;line-height:${ROW_LINE_HEIGHT};"><div style="${ELLIPSIS_STYLE}">${escapeHtml(label)}</div>${second}</div>`;
}

/** Rendered height of one row from {@link rowLabelHtml}, with `vPad` px of padding above and below. */
function rowHeight(fontSize: number, hasSecondary: boolean, vPad: number): number {
  return fontSize * ROW_LINE_HEIGHT * (hasSecondary ? 1 + SECONDARY_FONT_SCALE : 1) + 2 * vPad;
}

/**
 * Track list is laid out as CSS columns so a long tracklist fans out
 * sideways instead of forcing one tall, mostly-empty-feeling column —
 * landscape frames have the width to spare for a third column, portrait/
 * square ones cap out at two. Two-line rows (title + artist) are about twice
 * as tall, so fewer of them fit a column.
 */
function trackListLayout(
  dims: { width: number; height: number },
  trackCount: number,
  twoLine: boolean,
): { columns: number; maxVisible: number } {
  const isPortrait = dims.height > dims.width;
  const isSquareish = Math.abs(dims.width - dims.height) < dims.width * 0.15;
  const rowsPerColumn = twoLine ? (isPortrait ? 7 : 5) : isPortrait ? 10 : isSquareish ? 7 : 6;
  const maxColumns = isPortrait || isSquareish ? 2 : 3;
  const columns = Math.min(maxColumns, Math.max(1, Math.ceil(trackCount / rowsPerColumn)));
  return { columns, maxVisible: columns * rowsPerColumn };
}

// Cover shadow. filter:drop-shadow rather than box-shadow: WebKitGTK renders a
// box-shadow blur inside an SVG-as-image foreignObject as a hard-edged, clipped
// dark rectangle, while drop-shadow blurs correctly on every platform.
// Cover <img>s also carry decoding="sync" — without it WebKitGTK paints the
// SVG before the embedded data-URI images decode, so the first rasterization
// comes out with the cover missing.
const COVER_SHADOW = "filter:drop-shadow(0 20px 25px rgba(0,0,0,0.4))";

/**
 * A cover image on a share card: a data URI, cropped to fill its square
 * tile, or `{ uri, contain: true }` for art that must not be cropped (radio
 * station logos come in any shape), letterboxed on a dark tile the way
 * CoverArt's `contain` shows it in the app.
 */
export type ShareCoverImage = string | ShareCover;

/** The object form of a `ShareCoverImage`, carrying its fit. */
export interface ShareCover {
  uri: string;
  contain?: boolean;
}

function coverSrc(cover: ShareCoverImage): string {
  return typeof cover === "string" ? cover : cover.uri;
}

/** The `object-fit` (and, for a letterboxed cover, the tile behind it). */
function coverFit(cover: ShareCoverImage): string {
  return typeof cover !== "string" && cover.contain
    ? "object-fit:contain;background:#16171c;"
    : "object-fit:cover;";
}

function presentCovers(covers: (ShareCoverImage | null)[] | null | undefined): ShareCoverImage[] {
  return (covers ?? []).filter((c): c is ShareCoverImage => !!c && !!coverSrc(c));
}

/**
 * Renders either a single cover image or, when `stackUris` has 2+ entries, a
 * fanned stack of up to 4 — same offset/rotation/scale/opacity progression as
 * CoverStack.svelte's directional transforms (`translate(i*7, i*-5)
 * rotate(i*5deg) scale(1-i*0.05)`), expressed as a fraction of `size` so it
 * holds up at any card resolution. Painted back-to-front in DOM order so the
 * front cover (index 0) needs no explicit z-index.
 *
 * `fanLeft` mirrors the horizontal offset/rotation so the stack fans away
 * from, rather than into, the text column sitting beside it in landscape
 * layouts — the cover sits on the left with text to its right, so fanning
 * further right ran the back tiles under the title/metadata text.
 */
function buildCoverHtml(
  coverDataUri: ShareCoverImage | null,
  stackUris: (ShareCoverImage | null)[] | null | undefined,
  size: number,
  fanLeft = false,
): string {
  const stack = presentCovers(stackUris).slice(0, 4);
  if (stack.length >= 2) {
    const radius = Math.round(size * 0.06);
    const dxSign = fanLeft ? -1 : 1;
    const tiles = stack
      .map((cover, i) => {
        const dx = Math.round(i * size * 0.073 * dxSign);
        const dy = Math.round(i * size * -0.052);
        const rot = i * 5 * dxSign;
        const scale = 1 - i * 0.05;
        const opacity = 1 - i * 0.09;
        return `<img decoding="sync" src="${coverSrc(cover)}" style="position:absolute;inset:0;width:100%;height:100%;${coverFit(cover)}border-radius:${radius}px;${COVER_SHADOW};opacity:${opacity};transform:translate(${dx}px,${dy}px) rotate(${rot}deg) scale(${scale});" />`;
      })
      .reverse();
    return `<div style="position:relative;width:${size}px;height:${size}px;flex-shrink:0;">${tiles.join("")}</div>`;
  }
  const single = coverDataUri ?? stack[0] ?? null;
  return single
    ? `<img decoding="sync" src="${coverSrc(single)}" style="width:${size}px;height:${size}px;${coverFit(single)}border-radius:${Math.round(size * 0.06)}px;${COVER_SHADOW};flex-shrink:0;" />`
    : "";
}

/**
 * Renders a mosaic layout for horizontal share cards (mirroring
 * CoverMosaic.svelte): one big tile (covers[0]) spanning the top-left 2x2
 * (or 3x3, when that fills the grid exactly) unit cells, and every other cover a unit cell laid out row-major around it.
 * The grid math lives in `computeMosaicLayout` (shared with CoverMosaic).
 *
 * - Default (`fit` omitted): fixed height H = `size`, the original layout —
 *   1 big + up to 4 quarters (2 rows, up to 4 columns), capped at 5 covers.
 * - `fit` = `{ width, height }`: fills that box instead, growing extra columns
 *   and a third/fourth row while there are covers to put in them (up to
 *   `MOSAIC_FIT_MAX_COVERS`), without exceeding the box (#1496).
 * - Fewer than 2 covers: a single square tile (`fallbackSingleSize`).
 */
export const MOSAIC_FIT_MAX_COVERS = 16;

export function buildMosaicCoverHtml(
  coverDataUri: ShareCoverImage | null,
  stackUris: (ShareCoverImage | null)[] | null | undefined,
  size: number,
  fallbackSingleSize = size,
  fit?: { width: number; height: number; fillBox?: boolean },
): string {
  const stack = presentCovers(stackUris).slice(0, fit ? MOSAIC_FIT_MAX_COVERS : 5);
  if (stack.length < 2) {
    const single = coverDataUri ?? stack[0] ?? null;
    return single
      ? `<img decoding="sync" src="${coverSrc(single)}" style="width:${fallbackSingleSize}px;height:${fallbackSingleSize}px;${coverFit(single)}border-radius:${Math.round(fallbackSingleSize * 0.06)}px;${COVER_SHADOW};flex-shrink:0;" />`
      : "";
  }

  const bigCover = stack[0];
  const quarterCovers = stack.slice(1);
  const layout = computeMosaicLayout(
    fit
      ? {
          width: fit.width,
          height: fit.height,
          quarterCount: quarterCovers.length,
          minTile: Math.round(Math.min(fit.width, fit.height) * 0.1),
          maxRows: 8,
          maxCols: 8,
          fillBox: fit.fillBox,
        }
      : { width: Infinity, height: size, quarterCount: quarterCovers.length },
  );
  if (!layout) return "";
  const radius = Math.round(Math.min(layout.width, layout.height) * 0.06);
  const px = (v: number) => Math.round(v * 100) / 100;
  // Every track and tile gets an explicit pixel size. `fr` tracks (i.e.
  // `minmax(auto, 1fr)`) around bare `<img>`s let each image's intrinsic
  // size inflate its track, so non-square quarter covers came out as
  // unequal, non-square rows.
  const unit = px(layout.unit);
  const big = px(layout.heroSpan * layout.unit + (layout.heroSpan - 1) * layout.gap);
  const tile = (cover: ShareCoverImage, edge: number) =>
    `width:${edge}px;height:${edge}px;${coverFit(cover)}display:block;`;

  const quarterImages = quarterCovers
    .slice(0, layout.shown)
    .map((cover) => `<img decoding="sync" src="${coverSrc(cover)}" style="${tile(cover, unit)}" />`)
    .join("");

  return (
    `<div style="${COVER_SHADOW};flex-shrink:0;">` +
    `<div style="display:grid;grid-template-columns:repeat(${layout.cols}, ${unit}px);grid-template-rows:repeat(${layout.rows}, ${unit}px);gap:${layout.gap}px;width:${px(layout.width)}px;height:${px(layout.height)}px;border-radius:${radius}px;overflow:hidden;background:rgba(0,0,0,0.2);">` +
    `<img decoding="sync" src="${coverSrc(bigCover)}" style="${tile(bigCover, big)}grid-column:1 / span ${layout.heroSpan};grid-row:1 / span ${layout.heroSpan};" />` +
    quarterImages +
    `</div>` +
    `</div>`
  );
}

export function buildShareCardSvg(options: ShareCardOptions): {
  svg: string;
  width: number;
  height: number;
} {
  const dims =
    SHARE_ASPECT_RATIOS.find((r) => r.id === options.aspectRatio) ?? SHARE_ASPECT_RATIOS[0];
  const { width, height } = dims;
  const isDark = options.theme === "dark";
  const { primary: textPrimary, secondary: textSecondary } = cardTextColors(options.theme);
  const cardPad = Math.round(width * 0.06);
  // Portrait, square and 4:3 frames stack cover-then-text centered in the middle
  // of the canvas; wider frames (16:9) keep a side-by-side row so the wide aspect
  // isn't mostly empty gradient either side of a narrow text column. 4:3 is too
  // close to square for a side-by-side row to read well, so it sizes like a square
  // off its shorter side.
  const isPortrait = height > width;
  // Square or 4:3 (a deliberately wider cutoff than trackListLayout's own "squareish", which only governs column counts).
  const isBoxy = !isPortrait && width / height < 1.5;
  const isVertical = isPortrait || isBoxy;
  const shortSide = Math.min(width, height);
  // A very elongated portrait frame (9:16) has a lot more vertical room than
  // a mild one (3:4) at the same width, so content sized purely off width
  // reads small and leaves dead space top and bottom. Scale content up
  // relative to how much taller the frame is than a baseline 3:4 (1.33:1).
  const elongation = height / width;
  const contentScale = isPortrait ? Math.min(1.5, Math.max(1, elongation / 1.33)) : 1;
  // Without a track list the text block is just three short lines, so the
  // cover can claim a lot more of the frame than when it has to share space
  // with a multi-column list — size each variant for what it's actually
  // sitting next to rather than one flat ratio for both. This base fraction
  // stays flat regardless of how much text is actually present: a square or
  // mildly-elongated frame has no "extra" empty space to justify shrinking
  // the cover just because the text block is short (title-only artist/
  // playlist cards still want to look as substantial as an album card).
  const willShowTrackList = !!(
    options.includeTrackList &&
    options.tracks &&
    options.tracks.length > 0
  );
  const textLineCount = 1 + (options.subtitle ? 1 : 0) + (options.metadataLine ? 1 : 0);
  // The elongation boost (contentScale) exists to fill a *very* tall 9:16
  // frame's extra vertical room with bigger text — when there's barely any
  // text to begin with, that empty room isn't going to be filled either way,
  // so cap how much of the boost the cover absorbs instead of ballooning it
  // to fill the space on its own (e.g. a 9:16 artist card with just a name).
  // Tall portrait frames have plenty of room below the cover, so the text
  // reads bigger there than the cover-sizing scale alone would make it.
  // Square (1:1) frames center cover and labels vertically, so text uses a balanced scale.
  // A card with no cover (e.g. Top Genres) is just text, so it scales up to fill the frame.
  const noCover = !options.coverDataUri && !(options.coverStackDataUris ?? []).some(Boolean);
  const textScale = noCover
    ? isVertical
      ? Math.min(2.8, contentScale * 2)
      : 1.6 * Math.min(1, 1440 / width)
    : isBoxy
      ? 1.25 * (shortSide / width)
      : isPortrait
        ? Math.min(1.9, contentScale * 1.4)
        : contentScale;
  const coverContentScale =
    textLineCount >= 3
      ? contentScale
      : textLineCount === 2
        ? Math.min(contentScale, 1.15)
        : Math.min(contentScale, 1);
  // A long track list needs more of the frame for itself, so a cover sized
  // for a typical ~10-track album (no shrink) is too big once a list is
  // long enough to need its "+N more" overflow row — shrink gradually past
  // ~12 tracks, capped so it never gets *too* small either.
  // On 1:1 square cards, cover is sized to half the card width (0.50) without a track list
  // so the cover and labels center vertically with generous margins rather than crowding the top.
  const trackCount = options.tracks?.length ?? 0;
  const trackListHasSecondary = !!options.tracks?.some((t) => t.secondary);
  const listTuning = trackListHasSecondary ? TWO_LINE_LIST : ONE_LINE_LIST;
  const trackListDensityScale = willShowTrackList
    ? Math.max(0.82, 1 - Math.max(0, trackCount - 12) * 0.006)
    : 1;
  const coverSize = Math.round(
    isBoxy
      ? shortSide * (willShowTrackList ? 0.4 * trackListDensityScale : 0.5)
      : isPortrait
        ? width *
          (willShowTrackList
            ? 0.56 * trackListDensityScale * contentScale
            : 0.72 * coverContentScale)
        : Math.min(width, height) * (willShowTrackList ? 0.46 * trackListDensityScale : 0.6),
  );

  let trackListHtml = "";
  if (willShowTrackList && options.tracks) {
    const { columns, maxVisible } = trackListLayout(
      dims,
      options.tracks.length,
      trackListHasSecondary,
    );
    const visible = options.tracks.slice(0, maxVisible);
    const overflow = options.tracks.length - visible.length;
    const rowFontSize = Math.round(width * 0.017 * textScale * listTuning.rowFontScale);

    const rows = visible.map(
      (track) =>
        `<div style="display:flex;gap:10px;align-items:baseline;padding:4px 0;font-size:${rowFontSize}px;color:${textSecondary};break-inside:avoid;${rowBarStyle(track.percent, isDark)}">` +
        (track.number != null
          ? `<span style="min-width:1.8em;text-align:right;opacity:0.7;">${track.number}</span>`
          : "") +
        rowLabelHtml(track.title, track.secondary, rowFontSize) +
        `</div>`,
    );
    const overflowRow =
      overflow > 0
        ? `<div style="column-span:all;padding:4px 0;font-size:${rowFontSize}px;color:${textSecondary};opacity:0.7;">+${overflow} more</div>`
        : "";

    // Belt-and-suspenders against a pathological combination (a very long,
    // two-line-wrapped title plus a huge box-set tracklist): even though
    // trackListLayout already sizes for the expected case, cap the block's
    // own height and clip it so it can never overflow the frame padding.
    const trackListMaxHeight = Math.round(
      height *
        (noCover ? (isPortrait ? 0.5 : 0.62) : isPortrait ? 0.36 : 0.4) *
        listTuning.maxHeightScale,
    );

    trackListHtml =
      `<div style="margin-top:${Math.round(width * 0.025 * textScale)}px;text-align:left;width:100%;column-count:${columns};column-gap:${Math.round(width * 0.03)}px;max-height:${trackListMaxHeight}px;overflow:hidden;">` +
      rows.join("") +
      overflowRow +
      `</div>`;
  }

  const showTrackList = trackListHtml.length > 0;
  const textAlign = isVertical ? "center" : "left";
  const groupDirection = isVertical ? "column" : "row";
  const textBlockMaxWidth = isVertical ? Math.round(width * 0.82) : undefined;
  // With no cover the list is the whole card: let it span the content width so the bars read as a chart.
  const noCoverWidth = Math.round(width * (isVertical ? 0.82 : 0.8));
  const contentGap = Math.round(width * 0.035 * contentScale);

  // In landscape frames, the mosaic fills a box: coverSize tall and a safe
  // fraction of the available horizontal space wide, so the adjacent text
  // column (and track list) isn't squeezed or pushed offscreen. It grows
  // extra columns/rows inside that box when there are covers to fill them.
  const availWidth = width - 2 * cardPad - contentGap;
  const maxMosaicWidthFraction = willShowTrackList ? (width / height > 1.5 ? 0.48 : 0.45) : 0.54;
  const maxMosaicWidth = Math.round(availWidth * maxMosaicWidthFraction);
  // Portrait/square frames stack the cover above the text, so the mosaic gets
  // the full content width instead of a fanned stack of four.
  const portraitMosaicWidth = width - 2 * cardPad;
  // ...and the height left once the text block (estimated from its own font
  // sizes) is accounted for, so a tall frame can stack the
  // big tile above the grid instead of leaving the space empty.
  const listRows = willShowTrackList
    ? (() => {
        const { columns, maxVisible } = trackListLayout(dims, trackCount, trackListHasSecondary);
        const visible = Math.min(trackCount, maxVisible);
        return Math.ceil(visible / columns) + (trackCount > visible ? 1 : 0);
      })()
    : 0;
  const rowFont = width * 0.017 * textScale * listTuning.rowFontScale;
  // The title wraps to a second line (clamped at two) once it outgrows the text block.
  const titleFont = width * 0.046 * textScale;
  const titleBlockWidth = textBlockMaxWidth ?? maxMosaicWidth;
  const titleLines = options.title.length * titleFont * 0.55 > titleBlockWidth ? 2 : 1;
  // A logo is bounded to this height, so it's the title block's height when present.
  const logoMaxHeight = Math.round(titleFont * LOGO_HEIGHT_IN_TITLES);
  const titleHeight = options.titleLogoDataUri ? logoMaxHeight : titleFont * 1.25 * titleLines;
  const estTextHeight =
    titleHeight +
    (options.subtitle ? width * 0.026 * textScale * 1.3 + 6 : 0) +
    (options.metadataLine ? width * 0.019 * textScale * 1.3 + 6 : 0) +
    (listRows > 0
      ? width * 0.025 * textScale + listRows * rowHeight(rowFont, trackListHasSecondary, 4)
      : 0);
  const portraitMosaicHeight = Math.round(
    Math.max(
      coverSize * listTuning.portraitMosaicFloor,
      Math.min(
        height - 2 * cardPad - estTextHeight * listTuning.textHeightSlack - contentGap,
        coverSize * 2,
      ),
    ),
  );
  const hasMosaic = (options.coverStackDataUris ?? []).filter(Boolean).length >= 2;
  // Landscape: the mosaic grows to the height of the text column beside it (a
  // track list makes that taller than coverSize), never past the frame's padding.
  const landscapeMosaicHeight = Math.round(
    Math.min(height - 2 * cardPad, Math.max(coverSize, estTextHeight)),
  );

  const contentHtml = `
    <div xmlns="http://www.w3.org/1999/xhtml" style="${cardRootStyle(cardPad)}">
      <div style="display:flex;flex-direction:${groupDirection};align-items:center;gap:${contentGap}px;max-width:100%;${noCover ? `width:${noCoverWidth}px;` : ""}">
        ${
          !isVertical
            ? buildMosaicCoverHtml(
                options.coverDataUri,
                options.coverStackDataUris,
                coverSize,
                coverSize,
                {
                  width: maxMosaicWidth,
                  height: landscapeMosaicHeight,
                  fillBox: willShowTrackList,
                },
              )
            : hasMosaic
              ? buildMosaicCoverHtml(
                  options.coverDataUri,
                  options.coverStackDataUris,
                  coverSize,
                  coverSize,
                  { width: portraitMosaicWidth, height: portraitMosaicHeight },
                )
              : buildCoverHtml(options.coverDataUri, options.coverStackDataUris, coverSize, false)
        }
        <div style="min-width:0;${isVertical ? "" : "flex:1;"}display:flex;flex-direction:column;gap:2px;align-items:${isVertical ? "center" : "flex-start"};text-align:${textAlign};${noCover ? "width:100%;" : textBlockMaxWidth ? `max-width:${textBlockMaxWidth}px;` : ""}">
          ${
            options.titleLogoDataUri
              ? `<img decoding="sync" alt="${escapeHtml(options.title)}" src="${options.titleLogoDataUri}" style="max-width:100%;max-height:${logoMaxHeight}px;object-fit:contain;object-position:${isVertical ? "center" : "left"};filter:drop-shadow(0 4px 8px rgba(0,0,0,0.35));" />`
              : `<div style="font-size:${Math.round(titleFont)}px;font-weight:800;color:${textPrimary};line-height:1.25;padding-bottom:0.08em;overflow:hidden;text-overflow:ellipsis;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;">${escapeHtml(options.title)}</div>`
          }
          <div style="font-size:${Math.round(width * 0.026 * textScale)}px;font-weight:600;color:${textSecondary};margin-top:6px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:100%;">${escapeHtml(options.subtitle)}</div>
          <div style="font-size:${Math.round(width * 0.019 * textScale)}px;color:${textSecondary};margin-top:6px;">${escapeHtml(options.metadataLine)}</div>
          ${showTrackList ? trackListHtml : ""}
        </div>
      </div>
    </div>
  `;

  return { svg: cardFrameSvg({ ...options, width, height }, contentHtml), width, height };
}

interface StatsShareCardItem {
  label: string;
  secondary?: string | null;
  /** 0-100 share of the list's leader, for the proportional bar behind the row. */
  percent?: number | null;
}

export interface StatsShareCardSection {
  title: string;
  /** Pre-capped by the caller (e.g. top 5) — this builder renders whatever it's given. */
  items: StatsShareCardItem[];
  /** Cover data URIs (album art, or per-artist images for Top Artists)
   * shown as a CoverMosaic grid on the right of this section's list — omitted
   * or empty renders the section as text-only. */
  coverStackDataUris?: string[];
}

export interface StatsShareCardClockBucket {
  label: string;
  count: number;
}

export interface StatsShareCardOptions {
  aspectRatio: ShareAspectRatio;
  theme: ShareCardTheme;
  seed: string;
  backgroundColors?: string[];
  primaryColor?: string;
  rangeLabel: string;
  totalMinutesLabel: string;
  /** Top Artists/Albums/Songs/Genres, in that order, laid out as a 2x2 grid. */
  sections: StatsShareCardSection[];
  /** Morning/Afternoon/Evening/Late Night, in that order; empty omits the Time of Day bars. */
  clockBuckets: StatsShareCardClockBucket[];
}

/**
 * A distinct "Wrapped"-style summary card — not a single-entity card, so it
 * doesn't reuse buildShareCardSvg's cover/title/tracklist layout. Shares the
 * same background gradient, scrim, and LUMINOUS footer mark for visual
 * consistency with the entity cards.
 */
/**
 * Every size that decides the stats card's height, from its scale basis `s` (px). The markup and
 * the fit-to-frame estimate both read these, so the estimate can't drift from what is drawn.
 */
function statsMetrics(s: number, textBoost: number) {
  return {
    title: s * 0.05 * textBoost,
    subtitle: s * 0.026,
    subtitleTop: s * 0.006,
    subtitleBottom: s * 0.038,
    sectionTitle: s * 0.026 * textBoost,
    sectionTitleBottom: s * 0.006,
    sectionPad: s * 0.024,
    row: s * 0.021 * textBoost,
    rowPad: s * 0.005,
    gridGap: s * 0.022,
    clockTop: s * 0.028,
    clockBar: s * 0.1,
    clockLabelGap: s * 0.006,
    clockLabel: s * 0.018,
  };
}

export function buildStatsShareCardSvg(options: StatsShareCardOptions): {
  svg: string;
  width: number;
  height: number;
} {
  const dims =
    SHARE_ASPECT_RATIOS.find((r) => r.id === options.aspectRatio) ?? SHARE_ASPECT_RATIOS[0];
  const { width, height } = dims;
  // A very tall frame (9:16) stacks the four sections in one column, scaled up,
  // instead of leaving a 2x2 grid floating in empty space.
  const isTall = height / width >= 1.5;
  const sectionColumns = isTall ? 1 : 2;
  const textBoost = isTall ? 1.3 : 1;
  const isDark = options.theme === "dark";
  const {
    primary: textPrimary,
    secondary: textSecondary,
    tertiary: textTertiary,
  } = cardTextColors(options.theme);
  const cardBg = isDark ? "rgba(0,0,0,0.28)" : "rgba(255,255,255,0.4)";
  // Unlike the entity card (which only ever stacks a cover next to a short
  // text block), this card's content — title, a 2x2 grid of up to 5 rows
  // each, and a chart — is tall enough that sizing every metric off `width`
  // alone overflowed badly on landscape ratios, where `height` is the
  // actually-constrained dimension: the whole block ran well past the frame
  // and got clipped top and bottom by the centered layout. Basing every
  // font/padding/gap off whichever dimension is smaller keeps the content
  // within the frame on any aspect ratio, while the grid's own max-width
  // still scales off `width` so it uses the extra horizontal room a
  // landscape frame has instead of going unnecessarily narrow.
  // Rows with an artist are two lines tall, which can push the whole block past
  // the frame, so the basis shrinks until the estimated height fits (every
  // metric below is linear in it, so one proportional step lands on the fit).
  const sectionItemsHeight = (sec: StatsShareCardSection, font: number, vPad: number) =>
    sec.items.reduce((h, item) => h + rowHeight(font, !!item.secondary, vPad), 0);

  const hasClock = options.clockBuckets.length > 0;
  const estimateContentHeight = (s: number) => {
    const m = statsMetrics(s, textBoost);
    const sectionHeights = options.sections.map(
      (sec) =>
        2 * m.sectionPad +
        m.sectionTitle * ROW_LINE_HEIGHT +
        m.sectionTitleBottom +
        sectionItemsHeight(sec, m.row, m.rowPad),
    );
    const gridHeight = isTall
      ? sectionHeights.reduce((a, b) => a + b, 0) +
        m.gridGap * Math.max(0, sectionHeights.length - 1)
      : Math.max(0, ...sectionHeights.slice(0, 2)) +
        (sectionHeights.length > 2 ? m.gridGap + Math.max(0, ...sectionHeights.slice(2)) : 0);
    const clockHeight = hasClock
      ? m.clockTop + m.clockBar + m.clockLabelGap + m.clockLabel * ROW_LINE_HEIGHT
      : 0;
    return (
      (m.title + m.subtitle) * ROW_LINE_HEIGHT +
      m.subtitleTop +
      m.subtitleBottom +
      gridHeight +
      clockHeight
    );
  };
  // Symmetric padding
  const availableHeight = (s: number) => height - 2 * (s * 0.055);
  let scaleBasis = Math.min(width, height);
  for (let i = 0; i < 2; i++) {
    const est = estimateContentHeight(scaleBasis);
    const avail = availableHeight(scaleBasis);
    if (est > avail) scaleBasis *= (avail / est) * 0.98;
  }
  const pad = Math.round(scaleBasis * 0.055);

  const metrics = statsMetrics(scaleBasis, textBoost);
  const titleSize = Math.round(metrics.title);
  const subtitleSize = Math.round(metrics.subtitle);
  const sectionTitleSize = Math.round(metrics.sectionTitle);
  const rowSize = Math.round(metrics.row);
  const rowPad = Math.round(metrics.rowPad);
  const clockLabelSize = Math.round(metrics.clockLabel);

  // Shared geometry for each section's mosaic box: in 2-column grids, every
  // card in a row is stretched by CSS Grid to that row's tallest section, so
  // both cards in the row share that height (otherwise single-line Top Artists
  // and Top Genres collapse into wide strips beside square Top Albums/Songs).
  // Capping height at maxMosaicWidth keeps the mosaic square whenever vertical
  // space allows (4:3, 1:1, 3:4) while letting constrained wide frames (16:9)
  // use the full row height. On 1-column 9:16, capping both axes to the
  // section's own height keeps Top Artists/Genres square without padding them.
  const statsCoverSize = Math.round(scaleBasis * 0.15);
  const sectionInnerWidth =
    (Math.min(width * 0.86, width - 2 * pad) - (sectionColumns - 1) * Math.round(metrics.gridGap)) /
      sectionColumns -
    2 * Math.round(metrics.sectionPad);
  const maxMosaicWidth = Math.round(sectionInnerWidth * 0.42);
  const sectionHeightsPx = options.sections.map((sec) =>
    Math.max(rowHeight(rowSize, false, rowPad), sectionItemsHeight(sec, rowSize, rowPad)),
  );

  const sectionsHtml = options.sections
    .map((section, idx) => {
      const rowGap = Math.round(scaleBasis * 0.009);
      const rows = section.items
        .map(
          (item, i) =>
            `<div style="display:flex;gap:${rowGap}px;align-items:baseline;padding:${rowPad}px 0;font-size:${rowSize}px;color:${textSecondary};${rowBarStyle(item.percent, isDark)}">` +
            `<span style="min-width:1.6em;opacity:0.6;">${i + 1}</span>` +
            rowLabelHtml(item.label, item.secondary, rowSize) +
            `</div>`,
        )
        .join("");
      // Anchor the text column to the top-left of each card so section headings
      // align across a row even when one section has single-line rows and its
      // neighbor has two-line rows, while the mosaic stays vertically centered.
      const textBlock =
        `<div style="min-width:0;flex:1;align-self:flex-start;">` +
        `<div style="font-size:${sectionTitleSize}px;font-weight:800;color:${textPrimary};margin-bottom:${Math.round(metrics.sectionTitleBottom)}px;">${escapeHtml(section.title)}</div>` +
        rows +
        `</div>`;
      const hasCover = !!(section.coverStackDataUris && section.coverStackDataUris.length > 0);
      const rowStart = Math.floor(idx / sectionColumns) * sectionColumns;
      const rowHeightPx = Math.max(...sectionHeightsPx.slice(rowStart, rowStart + sectionColumns));
      const boxHeight = Math.round(Math.min(maxMosaicWidth, rowHeightPx));
      const statsMosaicBox = {
        width: isTall ? boxHeight : maxMosaicWidth,
        height: boxHeight,
        fillBox: true,
      };
      const coverHtml = hasCover
        ? buildMosaicCoverHtml(
            null,
            section.coverStackDataUris,
            statsMosaicBox.height,
            statsCoverSize,
            statsMosaicBox,
          )
        : "";
      return (
        `<div style="background:${cardBg};border-radius:${Math.round(scaleBasis * 0.016)}px;padding:${Math.round(metrics.sectionPad)}px;min-width:0;display:flex;align-items:center;gap:${Math.round(scaleBasis * 0.02)}px;">` +
        textBlock +
        coverHtml +
        `</div>`
      );
    })
    .join("");

  const maxClockCount = hasClock ? Math.max(1, ...options.clockBuckets.map((b) => b.count)) : 1;
  const clockBarMaxHeight = Math.round(metrics.clockBar);
  const clockHtml = hasClock
    ? `
    <div style="display:flex;align-items:flex-end;justify-content:center;gap:${Math.round(scaleBasis * 0.04)}px;margin-top:${Math.round(metrics.clockTop)}px;">
      ${options.clockBuckets
        .map((bucket) => {
          const barHeight = Math.max(
            4,
            Math.round((bucket.count / maxClockCount) * clockBarMaxHeight),
          );
          return (
            `<div style="display:flex;flex-direction:column;align-items:center;gap:${Math.round(metrics.clockLabelGap)}px;">` +
            `<div style="width:${Math.round(scaleBasis * 0.034)}px;height:${clockBarMaxHeight}px;display:flex;align-items:flex-end;">` +
            `<div style="width:100%;height:${barHeight}px;border-radius:${Math.round(scaleBasis * 0.007)}px;background:${textPrimary};opacity:0.75;"></div>` +
            `</div>` +
            `<span style="font-size:${clockLabelSize}px;color:${textTertiary};">${escapeHtml(bucket.label)}</span>` +
            `</div>`
          );
        })
        .join("")}
    </div>
  `
    : "";

  const contentHtml = `
    <div xmlns="http://www.w3.org/1999/xhtml" style="${cardRootStyle(pad)}">
      <div style="font-size:${titleSize}px;font-weight:800;color:${textPrimary};text-align:center;">${escapeHtml(options.rangeLabel)}</div>
      <div style="font-size:${subtitleSize}px;font-weight:600;color:${textSecondary};margin-top:${Math.round(metrics.subtitleTop)}px;margin-bottom:${Math.round(metrics.subtitleBottom)}px;text-align:center;">${escapeHtml(options.totalMinutesLabel)}</div>
      <div style="display:grid;grid-template-columns:repeat(${sectionColumns}, 1fr);gap:${Math.round(metrics.gridGap)}px;width:100%;max-width:${Math.round(width * 0.86)}px;">
        ${sectionsHtml}
      </div>
      ${clockHtml}
    </div>
  `;

  return { svg: cardFrameSvg({ ...options, width, height }, contentHtml), width, height };
}

export interface LyricsShareCardOptions {
  aspectRatio: ShareAspectRatio;
  theme: ShareCardTheme;
  seed: string;
  backgroundColors?: string[];
  primaryColor?: string;
  /** The excerpt to quote, one entry per lyric line, as chosen by the caller. */
  lines: string[];
  /** The song's cover, shown as a thumbnail in the attribution row; null omits it. */
  coverDataUri: ShareCoverImage | null;
  /** Song title and artist for the attribution row. */
  title: string;
  subtitle: string;
}

/** CJK, kana, Hangul and full-width forms render about one em wide. */
const WIDE_CHAR = /[ᄀ-ᅟ⺀-꓏가-힣豈-﫿︰-﹏＀-｠￠-￦]/;

/** Cyrillic and Greek letters run wider than Latin ones. */
const BROAD_CHAR = /[Ͱ-ϿЀ-ԯ]/;

/**
 * Lyric weight: Black for a short excerpt, Bold once it runs past this many lines, so a
 * long excerpt at a smaller size doesn't turn into a solid block.
 */
const LYRIC_BLACK_MAX_LINES = 5;
/** Bold measures about 5% narrower than Black in the card's fallback font (Segoe UI). */
const BOLD_WIDTH_SCALE = 0.95;

/**
 * Estimated rendered width of `text` in ems at Black weight. In Segoe UI Black (what the card
 * renders in on Windows, since the image can't load the app's web fonts) English measures
 * about 0.48 em a character, German 0.52 and Russian 0.56; 0.54 and 0.62 cover them along with
 * the per-line rounding in {@link lyricLineRows}.
 */
function estimateTextEms(text: string): number {
  let ems = 0;
  for (const ch of text) ems += WIDE_CHAR.test(ch) ? 1 : BROAD_CHAR.test(ch) ? 0.62 : 0.54;
  return ems;
}

/** A stretch of a line that wraps as one, after any space before it: a wide character, or a word. */
const WRAP_UNIT = new RegExp(`(\\s*)(${WIDE_CHAR.source}|(?:(?!${WIDE_CHAR.source})\\S)+)`, "g");

const LYRIC_LINE_HEIGHT = 1.22;
/** Space between two lyric lines, in ems. */
const LYRIC_LINE_GAP = 0.32;
/** Hanging indent, in ems, for the wrapped continuation of a long lyric line, so it can't be read as the next line. */
const LYRIC_HANGING_INDENT = 1;
/** Height of the quote mark above the lines, in lyric ems. */
const QUOTE_MARK_EMS = 1.1;

/**
 * Rows a lyric line wraps to at `font` px in a `width` px column, its continuation rows
 * narrowed by the hanging indent. `widthScale` narrows the estimate for lighter weights.
 * It wraps as the browser does, whole words at a time: a long word that doesn't fit leaves
 * the rest of its row empty, which dividing the line's length by the column would miss.
 * Wide characters break anywhere, as does a word longer than a whole row.
 */
function lyricLineRows(line: string, font: number, width: number, widthScale: number): number {
  const emWidth = font * widthScale;
  const space = estimateTextEms(" ") * emWidth;
  const indentedWidth = width - LYRIC_HANGING_INDENT * font;
  let rows = 1;
  let rowWidth = width;
  let used = 0;
  for (const [, gap, word] of line.matchAll(WRAP_UNIT)) {
    let wordWidth = estimateTextEms(word) * emWidth;
    const gapWidth = used > 0 && gap ? space : 0;
    if (used + gapWidth + wordWidth <= rowWidth) {
      used += gapWidth + wordWidth;
      continue;
    }
    if (used > 0) {
      rows++;
      rowWidth = indentedWidth;
    }
    while (wordWidth > rowWidth) {
      wordWidth -= rowWidth;
      rows++;
      rowWidth = indentedWidth;
    }
    used = wordWidth;
  }
  return rows;
}

/**
 * A quote card for a few lines of a song's lyrics: the lines in large type where
 * the other cards put their cover art, with the cover, title and artist in a
 * small attribution row beneath. The type shrinks until the wrapped lines fit
 * the frame, so long lines wrap rather than being cut off.
 */
export function buildLyricsShareCardSvg(options: LyricsShareCardOptions): {
  svg: string;
  width: number;
  height: number;
} {
  const dims =
    SHARE_ASPECT_RATIOS.find((r) => r.id === options.aspectRatio) ?? SHARE_ASPECT_RATIOS[0];
  const { width, height } = dims;
  const colors = cardTextColors(options.theme);
  const pad = Math.round(width * 0.07);
  const contentWidth = Math.min(width - 2 * pad, Math.round(Math.min(width, height) * 1.25));
  const availHeight = height - 2 * pad;
  // Sizes scale off the short side; a tall portrait frame (9:16) scales up further so the
  // quote fills its extra height instead of floating small in the middle of it.
  const portraitBoost = height > width ? Math.min(1.4, height / width / 1.2) : 1;
  const basis = Math.min(width, height) * portraitBoost;

  const thumb = Math.round(basis * 0.12);
  const titleFont = Math.round(basis * 0.032);
  const subtitleFont = Math.round(basis * 0.025);
  const attributionGap = Math.round(basis * 0.06);
  const attributionHeight = attributionGap + Math.max(thumb, (titleFont + subtitleFont) * 1.35);

  const isBlack = options.lines.length <= LYRIC_BLACK_MAX_LINES;
  const lyricWeight = isBlack ? 900 : 700;
  const widthScale = isBlack ? 1 : BOLD_WIDTH_SCALE;

  const estimateQuoteHeight = (font: number) => {
    const rows = options.lines.reduce(
      (sum, line) => sum + lyricLineRows(line, font, contentWidth, widthScale),
      0,
    );
    return (
      font * QUOTE_MARK_EMS +
      rows * font * LYRIC_LINE_HEIGHT +
      Math.max(0, options.lines.length - 1) * font * LYRIC_LINE_GAP
    );
  };
  // Start from a size where one short line fills the card, and step down until the wrapped
  // estimate fits; the floor keeps a pathological excerpt legible, and the block clips past it.
  const maxFont = basis * 0.085;
  // 0.018 of the short side is ~19 px on a 1080 px card (drawn at twice that in the exported
  // image): still readable viewed full size, and small enough for ten very long lines.
  const minFont = basis * 0.018;
  let lyricFont = maxFont;
  while (
    lyricFont > minFont &&
    estimateQuoteHeight(lyricFont) * 1.04 > availHeight - attributionHeight
  ) {
    lyricFont *= 0.94;
  }
  lyricFont = Math.round(Math.max(minFont, lyricFont));

  const linesHtml = options.lines
    .map(
      (line, i) =>
        `<div dir="auto" style="text-align:start;padding-inline-start:${LYRIC_HANGING_INDENT}em;text-indent:-${LYRIC_HANGING_INDENT}em;${i > 0 ? `margin-top:${Math.round(lyricFont * LYRIC_LINE_GAP)}px;` : ""}">${escapeHtml(line)}</div>`,
    )
    .join("");
  // Same cover tile, title weight and secondary colour as the entity card's, at attribution size.
  const cover = buildCoverHtml(options.coverDataUri, null, thumb);

  const contentHtml =
    `<div xmlns="http://www.w3.org/1999/xhtml" style="${cardRootStyle(pad)}">` +
    `<div style="width:${contentWidth}px;max-width:100%;display:flex;flex-direction:column;">` +
    `<div style="max-height:${Math.round(availHeight - attributionHeight)}px;overflow:hidden;">` +
    `<div aria-hidden="true" style="font-size:${Math.round(lyricFont * 2)}px;line-height:${QUOTE_MARK_EMS / 2};height:${Math.round(lyricFont * QUOTE_MARK_EMS)}px;font-weight:800;color:${colors.primary};opacity:0.35;">“</div>` +
    `<div style="font-size:${lyricFont}px;line-height:${LYRIC_LINE_HEIGHT};font-weight:${lyricWeight};color:${colors.primary};overflow-wrap:anywhere;">${linesHtml}</div>` +
    `</div>` +
    `<div style="display:flex;align-items:center;gap:${Math.round(basis * 0.025)}px;margin-top:${attributionGap}px;min-width:0;">` +
    cover +
    `<div style="min-width:0;flex:1;line-height:1.3;">` +
    `<div dir="auto" style="${ELLIPSIS_STYLE}text-align:start;font-size:${titleFont}px;font-weight:800;color:${colors.primary};">${escapeHtml(options.title)}</div>` +
    (options.subtitle
      ? `<div dir="auto" style="${ELLIPSIS_STYLE}text-align:start;font-size:${subtitleFont}px;font-weight:600;color:${colors.secondary};">${escapeHtml(options.subtitle)}</div>`
      : "") +
    `</div>` +
    `</div>` +
    `</div>` +
    `</div>`;

  return { svg: cardFrameSvg({ ...options, width, height }, contentHtml), width, height };
}

/** Loads an image, tolerating cross-origin/blocked sources by resolving with `null` instead of rejecting. */
async function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

/** Converts an arbitrary image URL (including Tauri asset URLs) to a data URI so it can be safely embedded in an SVG foreignObject and rasterized without tainting the canvas. */
export async function toDataUri(url: string): Promise<string | null> {
  if (url.startsWith("data:")) return url;
  try {
    const response = await fetch(url);
    const blob = await response.blob();
    return await new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.onerror = reject;
      reader.readAsDataURL(blob);
    });
  } catch {
    return null;
  }
}

/** Loads a built card SVG into an <img> and rasterizes it to a PNG blob at `scale`x the card's declared pixel size. Shared by rasterizeShareCard() and rasterizeStatsShareCard(). */
async function rasterizeSvg(
  svg: string,
  width: number,
  height: number,
  scale: number,
): Promise<Blob | null> {
  const svgDataUri = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  const img = await loadImage(svgDataUri);
  if (!img) return null;

  const canvas = document.createElement("canvas");
  canvas.width = width * scale;
  canvas.height = height * scale;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height);

  return new Promise((resolve) => {
    canvas.toBlob((blob) => resolve(blob), "image/png");
  });
}

export async function rasterizeShareCard(
  options: ShareCardOptions,
  scale = 2,
): Promise<Blob | null> {
  const { svg, width, height } = buildShareCardSvg(options);
  return rasterizeSvg(svg, width, height, scale);
}

export async function rasterizeStatsShareCard(
  options: StatsShareCardOptions,
  scale = 2,
): Promise<Blob | null> {
  const { svg, width, height } = buildStatsShareCardSvg(options);
  return rasterizeSvg(svg, width, height, scale);
}

export async function rasterizeLyricsShareCard(
  options: LyricsShareCardOptions,
  scale = 2,
): Promise<Blob | null> {
  const { svg, width, height } = buildLyricsShareCardSvg(options);
  return rasterizeSvg(svg, width, height, scale);
}

export function blobToBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = reader.result as string;
      resolve(result.slice(result.indexOf(",") + 1));
    };
    reader.onerror = reject;
    reader.readAsDataURL(blob);
  });
}
