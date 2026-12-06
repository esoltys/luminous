// Fails when a component (`.svelte`, stories excluded) spells a colour as a hex
// literal that ALLOWED below doesn't list for that file (#2609).
//
// Why: a hex literal ignores the theme. Themeable colour comes from the
// design tokens (src/lib/tokens/luminous.tokens.json, `bg-brand-*` and
// friends); a colour that must stay the same in every theme, such as a third-party
// logo or the brand gold surface, is either a fixed token or listed here with
// its reason. A listed colour the file no longer uses also fails, so the list
// stays the record of what is deliberately fixed.
//
// Stories are excluded: their colours are fixture data (a library's badge
// colour), not UI.
//
// Usage: bun run scripts/lint-hex-colours.ts
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SRC = path.join(ROOT, "src");

/**
 * Deliberately fixed colours, by file (relative to src/), lowercase. "any" is
 * for an illustration, whose whole palette is the picture.
 */
const ALLOWED: Record<string, { colours: string[] | "any"; reason: string }> = {
  "lib/components/TimeOfDayGraphic.svelte": {
    colours: "any",
    reason: "an illustration of the sky at each time of day; its palette is the picture",
  },
  "lib/components/SettingsThemes.svelte": {
    colours: [
      "#0d0b18",
      "#07050e",
      "#0a0813",
      "#8b5cf6",
      "#a78bfa",
      "#f3f4f6",
      "#9ca3af",
      "#1f1b2e",
    ],
    reason: "the starting colours of a new custom theme: user data the editor seeds, not UI",
  },
  "lib/components/WaveformSeekBar.svelte": {
    colours: ["#3b82f6", "#f59e0b", "#f9fafb"],
    reason: "frequency-band colours (bass, mids, highs), which mean the same in every theme",
  },
  "lib/components/MusicBrainzLoginModal.svelte": {
    colours: ["#ba478f", "#eb743b"],
    reason: "the MusicBrainz logo's colours",
  },
  "lib/components/SettingsIntegrations.svelte": {
    colours: ["#ba478f", "#eb743b", "#5865f2"],
    reason: "the MusicBrainz and Discord logos' colours",
  },
  "lib/components/PlayerBar.svelte": {
    colours: ["#ffffff"],
    reason: "the volume slider's white thumb, ringed in the accent",
  },
  "lib/components/Miniplayer.svelte": {
    colours: ["#ffffff"],
    reason: "the volume slider's white thumb, ringed in the accent",
  },
  "lib/components/PlaybackSpeedPanel.svelte": {
    colours: ["#ffffff"],
    reason: "the speed slider's white thumb, ringed in the accent",
  },
  "lib/components/PlaylistView.svelte": {
    colours: ["#c2410c", "#f59e0b"],
    reason: "the Smart playlist artwork's amber tint, the same in every theme",
  },
  "lib/components/AutoPlaylistDetailView.svelte": {
    colours: ["#4ade80"],
    reason: "the genre artwork's green tint when the genre has no colour of its own",
  },
};

/** `#` + 3, 4, 6 or 8 hex digits, not part of a longer word or an HTML entity (`&#123;`). */
const HEX_COLOUR = /(?<![\w&])#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})(?![\w-])/gi;

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return walk(full);
    return entry.name.endsWith(".svelte") && !entry.name.endsWith(".stories.svelte") ? [full] : [];
  });
}

/** Blanks out comments, keeping newlines so line numbers survive. */
function stripComments(text: string): string {
  const blank = (m: string) => m.replace(/[^\n]/g, " ");
  return text
    .replace(/\/\*[\s\S]*?\*\//g, blank)
    .replace(/<!--[\s\S]*?-->/g, blank)
    .replace(/(^|[ \t])\/\/[^\n]*/gm, blank);
}

const problems: string[] = [];
const used = new Map<string, Set<string>>();
for (const file of walk(SRC)) {
  const rel = path.relative(SRC, file).replaceAll("\\", "/");
  const text = stripComments(readFileSync(file, "utf-8"));
  const listed = ALLOWED[rel]?.colours;
  if (listed === "any") continue;
  const allowed = new Set(listed);
  for (const m of text.matchAll(HEX_COLOUR)) {
    const colour = m[0].toLowerCase();
    if (allowed.has(colour)) {
      used.set(rel, (used.get(rel) ?? new Set()).add(colour));
      continue;
    }
    const line = text.slice(0, m.index).split("\n").length;
    problems.push(`  src/${rel}:${line}  ${m[0]}`);
  }
}
for (const [rel, { colours }] of Object.entries(ALLOWED)) {
  if (colours === "any") continue;
  for (const colour of colours) {
    if (!used.get(rel)?.has(colour)) problems.push(`  src/${rel}  ${colour} is listed but unused`);
  }
}

if (problems.length > 0) {
  console.error(`✖ ${problems.length} hex colour problem${problems.length === 1 ? "" : "s"}:`);
  console.error(problems.join("\n"));
  console.error(
    "\nUse a design token (bg-brand-*, text-brand-*; see src/lib/tokens/luminous.tokens.json) for themeable colour. A colour that must not follow the theme goes in ALLOWED in scripts/lint-hex-colours.ts, with its reason; remove a listed colour the file no longer uses.",
  );
  process.exit(1);
}
console.log("✓ No unlisted hex colours in components");
