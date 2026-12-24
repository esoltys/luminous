/**
 * Where users go to report a problem or ask for help. Shared by the Help page
 * and Settings > About so the two entry points never point at different places.
 */

/** Opens GitHub's bug report form directly, rather than the raw issue list. */
export const REPORT_BUG_URL =
  "https://github.com/esoltys/luminous/issues/new?template=bug_report.yml";

/** Questions and usage help; matches the contact link in .github/ISSUE_TEMPLATE/config.yml. */
export const GET_HELP_URL = "https://www.reddit.com/r/LuminousMusicPlayer/";

export const GITHUB_REPO_URL = "https://github.com/esoltys/luminous";

/** Tip jars for supporting development; the same three the landing page offers. */
export const KOFI_URL = "https://ko-fi.com/K3K711LEE";
export const PAYPAL_URL = "https://paypal.me/ericjamessoltys";
export const GITHUB_SPONSORS_URL = "https://github.com/sponsors/esoltys";

/**
 * The bug form with its "OS & Version" field filled in. The parameter is the
 * field's id in .github/ISSUE_TEMPLATE/bug_report.yml.
 */
export function bugReportUrl(environment?: string): string {
  if (!environment) return REPORT_BUG_URL;
  return `${REPORT_BUG_URL}&environment=${encodeURIComponent(environment)}`;
}
