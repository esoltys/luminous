// Fails when a `.svelte` file under src/ is not part of the program built from
// tsconfig.json, the config `svelte-check` reads in `bun run check`.
//
// Why: a file outside the program is skipped without a message. Stories and
// routes are the likely ones, since nothing imports them: an `exclude` that hid
// the checker's copies of them left 73 files unchecked while `bun run check`
// passed (#522).
//
// Usage: bun run scripts/check-svelte-coverage.ts
import { execFileSync } from "node:child_process";
import { readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TSC = path.join(ROOT, "node_modules/@typescript/native/bin/tsc");

function toPosix(file: string): string {
  return file.replace(/\\/g, "/");
}

/**
 * Lists the `.svelte` files under `rootDir`/src that the program of
 * `rootDir`/tsconfig.json leaves out, as sorted paths relative to `rootDir`.
 * Throws if TypeScript can't list that program's files.
 */
export function findUncheckedSvelteFiles(rootDir: string): string[] {
  const listing = execFileSync(
    process.execPath,
    [TSC, "-p", "tsconfig.json", "--listFilesOnly", "--runExternalCode"],
    { cwd: rootDir, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
  );
  const checked = new Set(
    listing.split(/\r?\n/).map((file) => toPosix(path.relative(rootDir, file.trim()))),
  );
  return readdirSync(path.join(rootDir, "src"), { recursive: true, encoding: "utf8" })
    .filter((file) => file.endsWith(".svelte"))
    .map((file) => `src/${toPosix(file)}`)
    .filter((file) => !checked.has(file))
    .sort();
}

if (import.meta.main) {
  const unchecked = findUncheckedSvelteFiles(ROOT);
  if (unchecked.length > 0) {
    console.error(
      "Svelte files that are never type-checked (see `include`, `exclude` and `contentMappers` in tsconfig.json, #522):\n",
    );
    console.error(unchecked.join("\n"));
    process.exit(1);
  }
  console.log("check-svelte-coverage: ok");
}
