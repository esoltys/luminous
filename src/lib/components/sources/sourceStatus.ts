import type { PluralTranslate, SettingsCardStatus, Translate } from "../settingsCards";

const ok = (text: string): SettingsCardStatus => ({ kind: "ok", text });
const off = (text: string): SettingsCardStatus => ({ kind: "off", text });
const attention = (text: string): SettingsCardStatus => ({ kind: "attention", text });

/** What an overview card needs to know about one kind of source. */
export interface SourceCounts {
  /** Sources configured. */
  total: number;
  /** Sources that cannot be reached right now: a missing drive, or a failed connection check. */
  unavailable: number;
}

/** "3 folders", then ", 1 unavailable" when any are. `noun` and `problem` are plural keys. */
function countsText(
  p: PluralTranslate,
  { total, unavailable }: SourceCounts,
  noun: string,
  problem: string,
): string {
  const base = p(noun, total);
  return unavailable > 0 ? `${base}, ${p(problem, unavailable)}` : base;
}

/**
 * One-line status of the Watched folders card. A scan in progress outranks the counts, because
 * it is what the user is waiting on.
 */
export function folderSourcesStatus(
  t: Translate,
  p: PluralTranslate,
  s: SourceCounts & { scanning: boolean },
): SettingsCardStatus {
  if (s.total === 0) return off(t("settingsCards.noneAdded"));
  if (s.scanning) return ok(t("sidebar.scanning"));
  const text = countsText(p, s, "settingsCards.folderCount", "settingsCards.unavailableCount");
  return s.unavailable > 0 ? attention(text) : ok(text);
}

/**
 * One-line status of the OneDrive card. Without a Microsoft sign-in there is nothing to scan, and
 * the card says where to start and links there.
 */
export function onedriveSourcesStatus(
  t: Translate,
  p: PluralTranslate,
  s: { signedIn: boolean; total: number; syncing: boolean; openSignIn: () => void },
): SettingsCardStatus {
  if (!s.signedIn) {
    return { ...off(t("settingsCards.onedriveSignInFirst")), onclick: s.openSignIn };
  }
  if (s.total === 0) return off(t("settingsCards.noneAdded"));
  if (s.syncing) return ok(t("settings.webdavStatusSyncing"));
  return ok(p("settingsCards.folderCount", s.total));
}

/**
 * One-line status of the Remote WebDAV and Media servers cards. `unavailable` counts servers whose
 * connection check failed; a check still in flight is not a failure, so cards don't flash
 * "attention" while the page loads.
 */
export function remoteSourcesStatus(
  t: Translate,
  p: PluralTranslate,
  s: SourceCounts & { syncing: boolean },
): SettingsCardStatus {
  if (s.total === 0) return off(t("settingsCards.noneAdded"));
  if (s.syncing) return ok(t("settings.webdavStatusSyncing"));
  const text = countsText(p, s, "settingsCards.serverCount", "settingsCards.unreachableCount");
  return s.unavailable > 0 ? attention(text) : ok(text);
}
