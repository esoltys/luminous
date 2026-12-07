// Fails when a `svelte-ignore` comment silences an a11y_* warning without
// saying why, after its codes:
//
//   <!-- svelte-ignore a11y_click_events_have_key_events — fix in #2639 -->
//   <!-- svelte-ignore a11y_no_noninteractive_tabindex — focusable separator ... -->
//
// Why: each suppression is either a known gap with an issue that removes it, or
// a case the warning gets wrong, and the note says which. Svelte 5 reads any
// text after the last code (no trailing comma) as prose, so the note needs no
// extra comment line (docs/UI_CONVENTIONS.md "Accessibility", #2611).
//
// Usage: bun run scripts/lint-a11y-ignores.ts
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SRC = path.join(ROOT, "src");

export interface A11yIgnoreMatch {
  file: string;
  line: number;
  codes: string[];
  reason: string;
  raw: string;
}

/**
 * A svelte-ignore comment naming at least one a11y code, on one line or
 * several; group 1 is the codes, group 2 is what follows the codes.
 */
const A11Y_IGNORE =
  /<!--\s*svelte-ignore\s+((?:[\w$-]+\s*,\s*)*a11y_\w+(?:\s*,\s*[\w$-]+)*)([\s\S]*?)-->/g;

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return walk(full);
    return entry.name.endsWith(".svelte") && !entry.name.endsWith(".stories.svelte") ? [full] : [];
  });
}

/** Scans `.svelte` files under `srcDir` for `svelte-ignore a11y_*` comments. */
export function findA11yIgnores(rootDir: string): A11yIgnoreMatch[] {
  const srcDir = path.join(rootDir, "src");
  const matches: A11yIgnoreMatch[] = [];
  for (const file of walk(srcDir).sort()) {
    const text = readFileSync(file, "utf8");
    const rel = path.relative(rootDir, file).replace(/\\/g, "/");
    for (const match of text.matchAll(A11Y_IGNORE)) {
      const line = text.slice(0, match.index).split("\n").length;
      const codes = match[1]
        .split(",")
        .map((c) => c.trim())
        .filter((c) => c.startsWith("a11y_"));
      const reason = match[2].replace(/^\s*—\s*/, "").trim();
      matches.push({ file: rel, line, codes, reason, raw: match[0].replace(/\s+/g, " ") });
    }
  }
  return matches;
}

if (import.meta.main) {
  const failures = findA11yIgnores(ROOT)
    .filter((m) => m.reason === "")
    .map((m) => `${m.file}:${m.line}  ${m.raw}`);

  if (failures.length > 0) {
    console.error(
      'a11y suppressions without a note (add "— fix in #<issue>" or the reason it stays, #2611):\n',
    );
    console.error(failures.join("\n"));
    process.exit(1);
  }
  console.log("lint-a11y-ignores: ok");
}
