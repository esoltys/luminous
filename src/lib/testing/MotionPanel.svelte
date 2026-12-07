<script lang="ts">
  /**
   * Storybook-only page: Luminous's motion system — duration budget and easing
   * rules from docs/UI_CONVENTIONS.md, reduced-motion-aware Svelte transitions
   * from src/lib/utils/motion.ts, and celebration/feedback classes from
   * src/lib/styles/animations.css.
   */
  import { cubicOut } from "svelte/easing";
  import Button from "../components/Button.svelte";
  import { TOKENS } from "../tokens/dtcg";
  import { fade, fly, prefersReducedMotion, scale, slide } from "../utils/motion";

  const themeMorphToken = TOKENS.find((t) => t.path === "motion.theme-morph");
  if (!themeMorphToken)
    throw new Error("motion.theme-morph token missing from luminous.tokens.json");

  const reduced = $derived(prefersReducedMotion());

  const MOTION_TIERS = [
    {
      tier: "Frequent (100+/day)",
      duration: "0 ms (none)",
      examples: "Seek, volume drag, scroll, column resize, row selection, keyboard shortcuts",
    },
    {
      tier: "Press & toggle",
      duration: "100–160 ms",
      examples: "Button press, checkbox/toggle switch, hover colour",
    },
    {
      tier: "Tooltip & popover",
      duration: "125–200 ms",
      examples: "HelpTip, Popover, ContextMenu",
    },
    {
      tier: "Menu & list",
      duration: "150–250 ms",
      examples: "Filter chips, expandable list sections",
    },
    {
      tier: "Panel, drawer & dialog",
      duration: "200–300 ms",
      examples: "Modal, ConfirmDialog, sidebar/panel transitions",
    },
    {
      tier: "Theme morph / rare",
      duration: `${themeMorphToken.css} / celebrations`,
      examples: "Theme View Transition or @property morph; explicit-action celebrations only",
    },
  ] as const;

  const EASING_RULES = [
    {
      purpose: "Entrances and exits",
      easing: "ease-out (cubicOut)",
      note: "Never ease-in on exits",
    },
    {
      purpose: "Movement / repositioning",
      easing: "ease-in-out",
      note: "Layout shifts and drawers",
    },
    {
      purpose: "Hover and colour",
      easing: "ease",
      note: "CSS transitions for retriggerable states",
    },
  ] as const;

  let showTransitions = $state(true);
  let animKey = $state(0);

  const CSS_EFFECTS = [
    { className: "anim-heart-pulse", role: "Favouriting a track (explicit click only)" },
    { className: "anim-check-pop", role: "Completion check mark" },
    { className: "anim-card-materialize", role: "New item card entrance" },
    { className: "anim-milestone-bounce", role: "Rare milestone celebration" },
  ] as const;
</script>

<div class="w-[56rem] max-w-full p-5 flex flex-col gap-8 bg-brand-main text-brand-text-primary">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <p class="text-sm text-brand-text-secondary">
      Motion sources: <code>src/lib/utils/motion.ts</code>,
      <code>src/lib/styles/animations.css</code>, and <code>docs/UI_CONVENTIONS.md</code>. Toggle
      the Storybook <strong>Motion</strong> toolbar to compare full motion vs. reduced motion.
    </p>
    <span class="label-small chip-neutral px-2.5 py-1 rounded-full tabular-nums">
      {reduced ? "Reduced motion active" : "Full motion active"}
    </span>
  </div>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Duration budget &amp; easing</h2>
      <p class="text-sm text-brand-text-secondary">
        Frequency decides whether an interaction animates. No ordinary UI transition exceeds 300 ms.
      </p>
    </div>

    <table class="w-full text-sm border-collapse">
      <thead>
        <tr class="text-left text-brand-text-secondary border-b border-brand-border">
          <th class="label-heading py-2 pr-3">Tier</th>
          <th class="label-heading py-2 pr-3 w-44">Duration</th>
          <th class="label-heading py-2">Examples</th>
        </tr>
      </thead>
      <tbody>
        {#each MOTION_TIERS as row (row.tier)}
          <tr class="align-top border-b border-brand-border">
            <td class="py-2 pr-3 font-medium">{row.tier}</td>
            <td class="py-2 pr-3 tabular-nums text-brand-text-secondary">{row.duration}</td>
            <td class="py-2 text-brand-text-secondary">{row.examples}</td>
          </tr>
        {/each}
      </tbody>
    </table>

    <div class="grid gap-3 sm:grid-cols-3">
      {#each EASING_RULES as rule (rule.purpose)}
        <div class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-1">
          <span class="label-heading text-brand-text-secondary">{rule.purpose}</span>
          <code class="text-xs">{rule.easing}</code>
          <span class="text-xs text-brand-text-secondary">{rule.note}</span>
        </div>
      {/each}
    </div>
  </section>

  <section class="flex flex-col gap-3">
    <div class="flex items-center justify-between gap-3">
      <div>
        <h2 class="text-lg font-heading font-bold">Svelte transition wrappers</h2>
        <p class="text-sm text-brand-text-secondary">
          Import from <code>src/lib/utils/motion.ts</code>. Under reduced motion, <code>fly</code>
          and <code>scale</code> degrade to an opacity fade and <code>slide</code> collapses to instant.
        </p>
      </div>
      <Button variant="secondary" size="sm" onclick={() => (showTransitions = !showTransitions)}>
        {showTransitions ? "Hide" : "Show"}
      </Button>
    </div>

    <div class="grid gap-3 sm:grid-cols-4 min-h-20">
      <div class="p-3 rounded-lg bg-brand-sidebar border border-brand-border">
        <span class="label-small text-brand-text-secondary block mb-1">fly</span>
        {#if showTransitions}
          <div
            in:fly={{ y: 12, duration: 220, easing: cubicOut }}
            out:fly={{ y: 12, duration: 180, easing: cubicOut }}
            class="text-sm font-medium"
          >
            Panel entrance
          </div>
        {/if}
      </div>
      <div class="p-3 rounded-lg bg-brand-sidebar border border-brand-border">
        <span class="label-small text-brand-text-secondary block mb-1">scale</span>
        {#if showTransitions}
          <div
            in:scale={{ start: 0.92, duration: 180, easing: cubicOut }}
            out:scale={{ start: 0.92, duration: 150, easing: cubicOut }}
            class="text-sm font-medium"
          >
            Popover / menu
          </div>
        {/if}
      </div>
      <div class="p-3 rounded-lg bg-brand-sidebar border border-brand-border">
        <span class="label-small text-brand-text-secondary block mb-1">slide</span>
        {#if showTransitions}
          <div
            in:slide={{ duration: 200 }}
            out:slide={{ duration: 160 }}
            class="text-sm font-medium"
          >
            Drawer section
          </div>
        {/if}
      </div>
      <div class="p-3 rounded-lg bg-brand-sidebar border border-brand-border">
        <span class="label-small text-brand-text-secondary block mb-1">fade</span>
        {#if showTransitions}
          <div in:fade={{ duration: 180 }} out:fade={{ duration: 150 }} class="text-sm font-medium">
            Opacity only
          </div>
        {/if}
      </div>
    </div>
  </section>

  <section class="flex flex-col gap-3">
    <div class="flex items-center justify-between gap-3">
      <div>
        <h2 class="text-lg font-heading font-bold">CSS celebration &amp; feedback keyframes</h2>
        <p class="text-sm text-brand-text-secondary">
          Defined in <code>src/lib/styles/animations.css</code>. Triggered only by explicit user
          interactions (never from <code>$effect</code>).
        </p>
      </div>
      <Button variant="secondary" size="sm" onclick={() => (animKey += 1)}>Replay</Button>
    </div>

    {#key animKey}
      <div class="grid gap-3 sm:grid-cols-2">
        {#each CSS_EFFECTS as effect (effect.className)}
          <div
            class="p-3 rounded-lg bg-brand-sidebar border border-brand-border flex items-center justify-between gap-3"
          >
            <div>
              <code class="text-xs block">.{effect.className}</code>
              <span class="text-xs text-brand-text-secondary">{effect.role}</span>
            </div>
            <span
              class="w-7 h-7 rounded-full bg-brand-accent text-brand-accent-contrast flex items-center justify-center text-xs font-semibold shrink-0 {animKey >
              0
                ? effect.className
                : ''}"
              aria-hidden="true"
            >
              ✓
            </span>
          </div>
        {/each}
      </div>
    {/key}
  </section>
</div>
