import type { Song } from "../types";

/**
 * The songs a context menu acts on: the host's `preloaded` list, or one fetched as the menu opens so
 * every row's guard matches the detail view before anything is clicked. Call during component setup.
 *
 * `subject` names what to fetch (null when there is nothing to). `resolve` takes it as an argument
 * because callers read it before `onClose()` unmounts whatever supplies it.
 */
export function menuSongs<Subject>(
  preloaded: () => Song[] | undefined,
  subject: () => Subject | null,
  fetchSongs: (subject: Subject) => Promise<Song[]>,
) {
  let fetched = $state<Song[] | null>(null);
  let pending: Promise<Song[]> | null = null;

  const load = async (of: Subject) => {
    const songs = await fetchSongs(of);
    return Array.isArray(songs) ? songs : [];
  };

  $effect(() => {
    if (preloaded() !== undefined) return;
    const of = subject();
    if (of === null) {
      fetched = [];
      return;
    }
    let cancelled = false;
    const promise = load(of);
    pending = promise;
    promise
      .then((songs) => {
        if (!cancelled) fetched = songs;
      })
      .catch((err) => {
        console.error("Failed to fetch songs for menu:", err);
        if (!cancelled) fetched = [];
      })
      .finally(() => {
        if (pending === promise) pending = null;
      });
    return () => {
      cancelled = true;
    };
  });

  return {
    get loaded() {
      return preloaded() !== undefined || fetched !== null;
    },
    get current(): Song[] {
      return preloaded() ?? fetched ?? [];
    },
    async resolve(of: Subject | null): Promise<Song[]> {
      return preloaded() ?? fetched ?? pending ?? (of === null ? [] : load(of));
    },
  };
}
