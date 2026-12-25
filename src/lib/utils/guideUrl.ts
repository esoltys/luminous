/**
 * The one place that knows where the user guide lives on the web. The app
 * carries no copy of it (#3087). Kept free of stores so the website build
 * can import it too.
 */
import type { ManualLanguage } from "../locales/index";

export const GUIDE_BASE_URL = "https://esoltys.dev/luminous/guide/";

/**
 * The guide headings the app links to, by their id in `docs/user-guide/`.
 * `guideUrl.test.ts` checks that every language has each of them.
 */
export const GUIDE_SECTIONS = {
  gettingStarted: "getting-started",
  metadataEnrichment: "metadata-enrichment",
  visualizerEngine: "visualizer-engine",
} as const;

export type GuideSection = (typeof GUIDE_SECTIONS)[keyof typeof GUIDE_SECTIONS];

/**
 * The guide in `language`, or the page holding `section`: `<lang>/#<id>`
 * forwards to whichever page that is.
 */
export function guideUrl(language: ManualLanguage, section?: GuideSection): string {
  const anchor = section ? `#${section}` : "";
  return `${GUIDE_BASE_URL}${language.toLowerCase()}/${anchor}`;
}
