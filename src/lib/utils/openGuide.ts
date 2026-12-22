import { i18n } from "../stores/i18n.svelte";
import { openExternalUrl } from "./openExternalUrl";
import { guideUrl, type GuideSection } from "./guideUrl";

/** Opens the web guide in the app's language, at `section` when one is given. */
export function openGuide(section?: GuideSection) {
  return openExternalUrl(guideUrl(i18n.manualLanguage, section));
}
