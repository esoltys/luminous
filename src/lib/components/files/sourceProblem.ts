import { collectionStore } from "../../stores/collection.svelte";
import { i18n } from "../../stores/i18n.svelte";
import { navigationStore } from "../../stores/navigation.svelte";
import { onedriveStore } from "../../stores/onedrive.svelte";
import type { FileSource } from "../../types";

/** What a source that can't be listed offers besides Retry. */
export interface SourceRemedy {
  /** Why it can't be reached, in the settings window's words; `null` when the app doesn't know. */
  reason: string | null;
  label: string;
  run: () => void;
}

function serverNeedsPassword(source: FileSource): boolean {
  if (source.kind !== "webdav" && source.kind !== "subsonic") return false;
  const servers =
    source.kind === "webdav" ? collectionStore.webdavServers : collectionStore.subsonicServers;
  return Boolean(servers.find((server) => server.id === source.id)?.needsPassword);
}

/** Whether `source` has a problem the user needs to fix (missing password or sign-in). */
export function sourceNeedsAttention(source: FileSource): boolean {
  if (source.kind === "onedrive") return !onedriveStore.signedIn;
  return serverNeedsPassword(source);
}

/** The way to fix `source` from its view under Files. A device has no settings, so none. */
export function sourceRemedy(source: FileSource): SourceRemedy | null {
  if (source.kind === "device") return null;
  const { kind, id } = source;
  const settings: SourceRemedy = {
    reason: null,
    label: i18n.t("files.sourceSettings"),
    run: () => navigationStore.openSettings("sources", `source-${kind}`),
  };
  if (kind === "onedrive") {
    if (onedriveStore.signedIn) return settings;
    return {
      reason: i18n.t("settingsCards.onedriveSignInFirst"),
      label: i18n.t("files.signIn"),
      run: () => onedriveStore.openPanel(),
    };
  }
  if (kind === "folder") return settings;
  if (!serverNeedsPassword(source)) return settings;
  return {
    reason: i18n.t("settings.remoteNeedsPassword"),
    label: i18n.t("settings.remoteEnterPassword"),
    run: () => navigationStore.openSettings("sources", `password-${kind}-${id}`),
  };
}
