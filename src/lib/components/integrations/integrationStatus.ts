import type { PluralTranslate, SettingsCardStatus, Translate } from "../settingsCards";

/** The eight cards on Settings → Integrations; also the key of the open detail modal. */
export type IntegrationId =
  | "listenbrainz"
  | "lastfm"
  | "musicbrainz"
  | "fanart"
  | "discord"
  | "onedrive"
  | "picard"
  | "ffmpeg";

const ok = (text: string): SettingsCardStatus => ({ kind: "ok", text });
const off = (text: string): SettingsCardStatus => ({ kind: "off", text });
const attention = (text: string): SettingsCardStatus => ({ kind: "attention", text });

/**
 * One-line status for each overview card, derived from plain values so every row is testable
 * without rendering. While the app is offline the online cards show "Offline" instead; callers
 * apply that with `offlineStatus`.
 */
export function offlineStatus(t: Translate): SettingsCardStatus {
  return off(t("settings.offlineLabel"));
}

const connectedAs = (t: Translate, name: string) => ok(t("settingsCards.connectedAs", { name }));

export function listenbrainzStatus(t: Translate, username: string | null): SettingsCardStatus {
  return username ? connectedAs(t, username) : off(t("settingsCards.notConnected"));
}

export function lastfmStatus(
  t: Translate,
  s: { username: string | null; credentialsConfigured: boolean; pendingToken: string | null },
): SettingsCardStatus {
  if (s.username && s.credentialsConfigured) return connectedAs(t, s.username);
  if (s.username) return attention(t("settingsCards.needsApiKey"));
  if (s.pendingToken) return attention(t("settingsCards.awaitingAuth"));
  return off(t("settingsCards.notConnected"));
}

/** MusicBrainz is looked up without an account, so there is nothing to connect. */
export function musicbrainzStatus(t: Translate): SettingsCardStatus {
  return ok(t("settingsCards.noAccountNeeded"));
}

export function fanartStatus(
  t: Translate,
  s: { has_custom_key: boolean; has_env_key: boolean; has_build_key: boolean },
): SettingsCardStatus {
  if (s.has_custom_key) return ok(t("settingsCards.usingOwnKey"));
  if (s.has_env_key) return ok(t("settingsCards.usingEnvKey"));
  if (s.has_build_key) return ok(t("settingsCards.usingDefaultKey"));
  return attention(t("settingsCards.noApiKey"));
}

export function discordStatus(
  t: Translate,
  s: { enabled: boolean; status: "connected" | "disconnected" | "not_running" },
): SettingsCardStatus {
  if (!s.enabled) return off(t("common.off"));
  if (s.status === "connected") return ok(t("discord.statusConnected"));
  if (s.status === "not_running") return attention(t("discord.statusNotRunning"));
  return off(t("discord.statusDisconnected"));
}

export function onedriveStatus(
  t: Translate,
  s: { signedIn: boolean; displayName: string | null; email: string | null },
): SettingsCardStatus {
  if (!s.signedIn) return off(t("settingsCards.notConnected"));
  const account = s.displayName || s.email;
  return account ? connectedAs(t, account) : ok(t("onedrive.statusConnected"));
}

/** The Local tools cards say only whether the tool was found, so that the two read alike. */
export function localToolStatus(t: Translate, available: boolean): SettingsCardStatus {
  return available ? ok(t("settingsCards.found")) : attention(t("settingsCards.notFound"));
}

/** FFmpeg's status in its detail window, which also names the version. */
export function ffmpegStatus(
  t: Translate,
  s: { available: boolean; version: string | null },
): SettingsCardStatus {
  return s.available && s.version
    ? ok(t("settingsCards.version", { version: s.version }))
    : localToolStatus(t, s.available);
}

/** Status of the Blocked online metadata card: how many online matches are never applied. */
export function blockedMetadataStatus(
  t: Translate,
  p: PluralTranslate,
  count: number,
): SettingsCardStatus {
  return count === 0
    ? off(t("settingsCards.noneBlocked"))
    : ok(p("settingsCards.blockedCount", count));
}
