import { i18n } from "$lib/stores/i18n.svelte";
import { toastStore } from "$lib/stores/toast.svelte";

const announced = new Set<string>();

/**
 * Says why `source` (a remote server's name) is syncing when its songs are being
 * reread to replace covers that were wrongly shared between albums. Once per
 * source each run, however many progress events report it.
 */
export function announceCoverRepair(source: string): void {
  if (announced.has(source)) return;
  announced.add(source);
  toastStore.channel("library").show(i18n.t("settings.coverRepairSync", { name: source }), "info");
}
