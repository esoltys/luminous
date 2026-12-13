import { i18n } from "../stores/i18n.svelte";

/**
 * The display name of a built-in equalizer preset. The locale key is the
 * preset's name in camelCase plus "Preset" ("Full Bass & Treble" →
 * `equalizer.fullBassTreblePreset`), so a new built-in needs only its locale
 * strings. A name with no key (a user preset, or one the backend has since
 * retired) shows as stored.
 */
export function builtinPresetLabel(name: string): string {
  const words = name
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
  if (words.length === 0) return name;
  const camel =
    words[0] +
    words
      .slice(1)
      .map((w) => w[0].toUpperCase() + w.slice(1))
      .join("");
  return i18n.t(`equalizer.${camel}Preset`, {}, name);
}
