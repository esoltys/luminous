/**
 * Story parameters that turn off axe rules a story is known to break, for
 * `bun run test:a11y` and the Storybook a11y panel. Every waiver names the
 * issue that removes it, or the reason it stays, so it can't be added
 * silently:
 *
 *   parameters: { ...a11yWaivers({ "target-size": { issue: 2646 } }) }
 *
 * Spread it into an object literal: Svelte CSF only reads `parameters` written
 * as one, on `defineMeta` and on `<Story>` alike.
 *
 * A waiver turns the rule off for the whole story under every theme; axe
 * can't scope one rule to one element. Waive on the story that fails rather
 * than in `defineMeta`, unless every story of the component fails the same
 * way.
 */

type Waiver =
  /** The open issue whose fix removes this waiver. */
  | { issue: number }
  /** Why the rule doesn't apply here, e.g. a WCAG exemption. */
  | { reason: string };

/** axe rule id, e.g. "color-contrast" (https://dequeuniversity.com/rules/axe/). */
type AxeRuleId = string;

export function a11yWaivers(waivers: Record<AxeRuleId, Waiver>) {
  const rules = Object.fromEntries(Object.keys(waivers).map((id) => [id, { enabled: false }]));
  return { a11y: { options: { rules } } };
}
