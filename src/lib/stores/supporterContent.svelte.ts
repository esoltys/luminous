/**
 * Whether Supporting Luminous holds something its reader hasn't seen (#3395): the view itself
 * until it is first opened, then an add-on this build can offer that wasn't there before, or a
 * new version of an owned one. The app icon shows a dot for it.
 */
import { invoke } from "@tauri-apps/api/core";
import { ADDON_BUNDLES, ADDON_CATALOG, ADDON_VISUALIZERS } from "../addons/catalog";
import { SUPPORT_EXTRAS } from "../support/catalog";
import { addonsStore } from "./addons.svelte";

/** Comma-joined: `view`, add-on ids, and `id@version` for owned add-ons. Per computer. */
const KEY = "supporter_content_seen";
const VIEW = "view";

const ADDON_IDS = [
  ...ADDON_CATALOG,
  ...ADDON_VISUALIZERS,
  ...ADDON_BUNDLES.flatMap((bundle) => bundle.items),
].map((addon) => addon.id);

class SupporterContentStore {
  /** `null` until the saved answer is in, so the dot never flashes on for something seen. */
  private seen = $state<Set<string> | null>(null);
  private loading: Promise<void> | null = null;

  load(): Promise<void> {
    this.loading ??= invoke<Record<string, string>>("get_all_app_settings")
      .then((settings) => {
        this.seen = new Set(settings?.[KEY]?.split(",").filter(Boolean));
      })
      .catch((e) => console.error("Failed to load the seen supporter content:", e));
    return this.loading;
  }

  /** Forgets what was loaded. For tests. */
  reset() {
    this.seen = null;
    this.loading = null;
  }

  get hasNew(): boolean {
    const seen = this.seen;
    if (!seen) return false;
    if (!seen.has(VIEW)) return true;
    return this.offered().some(
      ({ id, version }) => !seen.has(id) || (version !== undefined && isUpdate(seen, id, version)),
    );
  }

  /** Records everything on offer as seen. Supporting Luminous calls it while it is open. */
  markSeen() {
    this.record(this.offered(), true);
  }

  /** Records the version of a newly bought add-on, so that only a later one counts as new. */
  recordFirstVersions() {
    const seen = this.seen;
    if (!seen) return;
    this.record(
      this.offered().filter(({ id }) => seen.has(id) && versionsOf(seen, id).length === 0),
      false,
    );
  }

  private offered(): { id: string; version?: string }[] {
    return [
      ...SUPPORT_EXTRAS.map(({ id }) => ({ id })),
      ...ADDON_IDS.filter((id) => addonsStore.stateOf(id) !== "unavailable").map((id) => ({
        id,
        version: (addonsStore.themes[id] ?? addonsStore.visualizers[id])?.version,
      })),
    ];
  }

  private record(addons: { id: string; version?: string }[], viewed: boolean) {
    if (!this.seen) return;
    const next = new Set(this.seen);
    if (viewed) next.add(VIEW);
    for (const { id, version } of addons) {
      next.add(id);
      if (version === undefined) continue;
      for (const old of versionsOf(next, id)) next.delete(old);
      next.add(`${id}@${version}`);
    }
    // Versions replace one another, so compare the entries rather than the count.
    if (next.size === this.seen.size && [...next].every((entry) => this.seen?.has(entry))) return;
    this.seen = next;
    invoke("set_app_setting", { key: KEY, value: [...next].join(",") }).catch((e) =>
      console.error("Failed to save the seen supporter content:", e),
    );
  }
}

function versionsOf(seen: Set<string>, id: string): string[] {
  return [...seen].filter((entry) => entry.startsWith(`${id}@`));
}

function isUpdate(seen: Set<string>, id: string, version: string): boolean {
  return versionsOf(seen, id).length > 0 && !seen.has(`${id}@${version}`);
}

export const supporterContentStore = new SupporterContentStore();
