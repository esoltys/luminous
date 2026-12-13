/**
 * Circular country flag SVG lookup powered by `circle-flags` (MIT).
 * Maps ISO 3166-1 alpha-2 country codes (e.g. "NL", "NZ", "US") to bundled SVG asset URLs.
 */

const flagModules = import.meta.glob("/node_modules/circle-flags/flags/[a-z][a-z].svg", {
  query: "?url",
  import: "default",
  eager: true,
}) as Record<string, string>;

const FLAG_BY_CODE = new Map<string, string>();
for (const [path, url] of Object.entries(flagModules)) {
  const match = /\/([a-z]{2})\.svg$/i.exec(path);
  if (match) {
    FLAG_BY_CODE.set(match[1].toUpperCase(), url);
  }
}

/**
 * Returns the asset URL for a circular country flag SVG for an ISO 3166-1 alpha-2
 * country code (case-insensitive), or `null` when no matching flag exists.
 */
export function countryFlagUrl(code: string | null | undefined): string | null {
  const clean = code?.trim().toUpperCase();
  if (!clean || !/^[A-Z]{2}$/.test(clean)) return null;
  return FLAG_BY_CODE.get(clean) ?? null;
}
