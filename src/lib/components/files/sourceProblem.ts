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
  const servers =
    kind === "webdav" ? collectionStore.webdavServers : collectionStore.subsonicServers;
  if (!servers.find((server) => server.id === id)?.needsPassword) return settings;
  return {
    reason: i18n.t("settings.remoteNeedsPassword"),
    label: i18n.t("settings.remoteEnterPassword"),
    run: () => navigationStore.openSettings("sources", `password-${kind}-${id}`),
  };
}
