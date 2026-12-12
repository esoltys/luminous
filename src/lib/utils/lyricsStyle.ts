/**
 * Dimmed states for synced lyrics, shared by the miniplayer and the full lyrics view.
 *
 * Fading the lines and words that are not current is the point of karaoke-style lyrics, so these
 * are the one deliberate use of alpha on theme text. Everywhere else, readable text uses the
 * theme text colours at full strength (docs/UI_CONVENTIONS.md "Readable text has no alpha");
 * `scripts/lint-text-alpha.ts` skips this file for that reason. Keep the class names written out
 * in full so Tailwind can see them.
 */

/** A line that is not the one currently being sung. */
export const LYRIC_LINE_IDLE = "text-brand-text-secondary/35 hover:text-brand-text-secondary/60";

/** A word of the current line that has already been sung (or a lit break dot). */
export const LYRIC_WORD_SUNG =
  "text-brand-text-primary opacity-100 filter drop-shadow-[0_0_6px_var(--color-brand-accent)]";

/** A word of the current line that has not been sung yet. */
export const LYRIC_WORD_UNSUNG = "text-brand-text-primary/40 opacity-40";

/**
 * Number of dots (1–3) lit on an active instrumental break across its duration.
 * Splits `[startMs, nextStartMs)` into three equal thirds so the listener can see
 * when singing resumes; defaults to all 3 when the next line's time is unknown.
 */
export function litBreakDots(
  currentMs: number,
  startMs: number,
  nextStartMs: number | undefined,
): 1 | 2 | 3 {
  if (nextStartMs === undefined || nextStartMs <= startMs) {
    return 3;
  }
  const progress = (currentMs - startMs) / (nextStartMs - startMs);
  if (progress >= 2 / 3) return 3;
  if (progress >= 1 / 3) return 2;
  return 1;
}

/**
 * The button inside a click-to-seek lyric line. The `<p>` keeps the line's size, colour and
 * animation; the button only supplies the keyboard and screen-reader affordance (a real "button"
 * the user can Tab to and press), so it inherits everything and shows a focus ring. Use it for
 * every lyric line that seeks, in the full lyrics view and the miniplayer.
 */
export const LYRIC_LINE_BUTTON =
  "block w-full cursor-pointer text-inherit text-center rounded-md focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-brand-accent";
