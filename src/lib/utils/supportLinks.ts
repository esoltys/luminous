/** The web addresses the app sends people to for help, news and support. */

export const HOMEPAGE_URL = "https://esoltys.dev/luminous";

/** Opens GitHub's bug report form directly, rather than the raw issue list. */
export const REPORT_BUG_URL =
  "https://github.com/esoltys/luminous/issues/new?template=bug_report.yml";

/**
 * The feedback form for people without a GitHub account, created by
 * scripts/feedback-form/. The website and user guide link to the same form.
 */
export const FEEDBACK_FORM_URL =
  "https://docs.google.com/forms/d/e/1FAIpQLSfIfcHbyptNi7pZo71_O-gMH9v3RPDjHJO9s9y976Rk-6hhog/viewform";

/** Questions and usage help; matches the contact link in .github/ISSUE_TEMPLATE/config.yml. */
export const GET_HELP_URL = "https://www.reddit.com/r/LuminousMusicPlayer/";

export const GITHUB_REPO_URL = "https://github.com/esoltys/luminous";

/** Tip jars for supporting development; the same three the landing page offers. */
export const KOFI_URL = "https://ko-fi.com/K3K711LEE";
export const PAYPAL_URL = "https://paypal.me/ericjamessoltys";
export const GITHUB_SPONSORS_URL = "https://github.com/sponsors/esoltys";

/** Creator music and merch shown in Supporting Luminous across Windows and Linux. */
export const BANDCAMP_ALBUM_URL = "https://ericsoltys.bandcamp.com/album/luminous";
export const REDBUBBLE_SHIRT_URL =
  "https://www.redbubble.com/i/t-shirt/Lift-Each-Other-Up-by-esoltys/164541611/lrcw";

/**
 * The bug form with its "OS & Version" field filled in. The parameter is the
 * field's id in .github/ISSUE_TEMPLATE/bug_report.yml.
 */
export function bugReportUrl(environment?: string): string {
  if (!environment) return REPORT_BUG_URL;
  return `${REPORT_BUG_URL}&environment=${encodeURIComponent(environment)}`;
}

/**
 * The feedback form with "App version and system" filled in. The entry id is
 * the one `setup` in scripts/feedback-form/Code.gs logs.
 */
export function feedbackFormUrl(environment?: string): string {
  if (!environment) return FEEDBACK_FORM_URL;
  return `${FEEDBACK_FORM_URL}?usp=pp_url&entry.805130122=${encodeURIComponent(environment)}`;
}
