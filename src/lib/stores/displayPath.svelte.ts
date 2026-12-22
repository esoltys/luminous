/**
 * What the user reads for a file or folder path (#2972).
 *
 * The Flatpak file portal hands the app paths like
 * `/run/user/1000/doc/<id>/Music`. Those stay the paths that are stored and
 * passed to the backend; these functions translate them for display only. Every
 * other path comes back unchanged.
 */
import { invoke } from "@tauri-apps/api/core";
import { SvelteMap } from "svelte/reactivity";

/** A portal document: everything below it moves with it. */
const PORTAL_ROOT = /^\/run\/(?:user\/\d+|flatpak)\/doc\/[^/]+\/[^/]+/;

/** Portal root → host location, for the roots the backend could resolve. */
const hostRoots = new SvelteMap<string, string>();
const lookups = new Map<string, Promise<void>>();

/** Asks the backend about a root once per session. */
function lookUp(root: string): Promise<void> {
  let lookup = lookups.get(root);
  if (!lookup) {
    lookup = (async () => {
      try {
        const host = await invoke<string | null>("resolve_display_path", { path: root });
        if (host) hostRoots.set(root, host);
      } catch (err) {
        console.error("Failed to resolve a display path:", err);
      }
    })();
    lookups.set(root, lookup);
  }
  return lookup;
}

function translate(path: string, root: string): string {
  const host = hostRoots.get(root);
  return host ? host + path.slice(root.length) : path;
}

/**
 * The path to render. Reactive: a portal path reads as stored until the backend
 * answers, then updates wherever it is shown.
 */
export function displayPath(path: string | null | undefined): string {
  if (!path) return "";
  const root = PORTAL_ROOT.exec(path)?.[0];
  if (!root) return path;
  void lookUp(root);
  return translate(path, root);
}

/** {@link displayPath} for one-off uses such as the clipboard: waits for the answer. */
export async function resolveDisplayPath(path: string): Promise<string> {
  const root = PORTAL_ROOT.exec(path)?.[0];
  if (!root) return path;
  await lookUp(root);
  return translate(path, root);
}

/**
 * The reverse of {@link displayPath}, for editable path fields: text under a
 * shown host location goes back to the portal path the app can open.
 */
export function storedPath(shown: string): string {
  for (const [root, host] of hostRoots) {
    if (shown === host || shown.startsWith(`${host}/`)) return root + shown.slice(host.length);
  }
  return shown;
}
