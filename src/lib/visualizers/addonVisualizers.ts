/** Offers an add-on's visualizer in the selector for exactly as long as it is owned. */
import { addonsStore } from "../stores/addons.svelte";
import { addonFrameUrl } from "../utils/addonBridge";
import { registerPreset } from "./registry.svelte";
import { shaderPreset } from "./shaderPreset";

/** Follows the add-on store from now on; returns a function that stops and unregisters. */
export function syncAddonVisualizers(): () => void {
  let url: string | null = null;
  let remove: (() => void) | null = null;
  const sync = () => {
    const pack = Object.values(addonsStore.visualizers).find(
      (v) => addonsStore.stateOf(v.id) === "owned",
    );
    const next = pack ? addonFrameUrl(pack.id, pack.visualizerEntry) : null;
    if (next === url) return;
    url = next;
    remove?.();
    remove = next ? registerPreset(shaderPreset(next)) : null;
  };
  const unsubscribe = addonsStore.subscribe(sync);
  sync();
  return () => {
    unsubscribe();
    remove?.();
    remove = null;
    url = null;
  };
}
