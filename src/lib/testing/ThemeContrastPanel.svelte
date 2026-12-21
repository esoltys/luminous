<!--
  @component
  Storybook-only panel: the live theme's text colours on bg-main with their contrast ratios,
  the cover the Luminous theme is reading, and two effects that change under reduced motion.
  Colours are read back from the page, so the panel shows what ThemeStore actually painted.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "../utils/motion";
  import { calculateContrastRatio } from "../utils/colorUtils";
  import { formatNumber } from "../stores/i18n.svelte";
  import { buildExtractedColors, themeStore } from "../stores/theme.svelte";
  import { ARTWORK_FIXTURES, artworkFixtureCoverUrl } from "./artworkFixtures";

  // The fixture whose colours ThemeStore currently holds, found by rebuilding
  // each fixture's colours (deterministic), so the panel needs no props.
  const FIXTURE_COLORS = ARTWORK_FIXTURES.map((f) => ({
    fixture: f,
    colors: buildExtractedColors(f.counts),
  }));
  const fixture = $derived.by(() => {
    const held = themeStore.artworkColors;
    if (!held) return undefined;
    return FIXTURE_COLORS.find(
      ({ colors }) => colors.primary === held.primary && colors.accent === held.accent,
    )?.fixture;
  });

  /** WCAG AA for normal-size text, which every sample below must meet. */
  const MIN_CONTRAST = 4.5;

  const SAMPLES = [
    { variable: "--color-text-primary", label: "Primary text" },
    { variable: "--color-text-secondary", label: "Secondary text" },
    { variable: "--color-accent-text", label: "Accent text" },
    { variable: "--color-accent-text-hover", label: "Accent text, hover" },
  ] as const;

  let probe: HTMLDivElement;
  let ratios = $state<Record<string, number>>({});
  let shown = $state(true);
  let pulsing = $state(false);

  // Resolves a theme variable to the colour the browser actually paints, as
  // hex. Theme colours are hex, which computes to rgb()/rgba(); anything else
  // (a color-mix() result, say) would be misread, so it fails loudly instead.
  function painted(variable: string): string {
    probe.style.color = `var(${variable})`;
    const computed = getComputedStyle(probe).color;
    const channels = /^rgba?\(([\d.]+), ([\d.]+), ([\d.]+)/.exec(computed);
    if (!channels) throw new Error(`${variable} computes to ${computed}, not rgb()`);
    const [r, g, b] = channels.slice(1).map(Number);
    return `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;
  }

  function measure() {
    const bg = painted("--bg-main");
    ratios = Object.fromEntries(
      SAMPLES.map((s) => [s.variable, calculateContrastRatio(painted(s.variable), bg)]),
    );
  }

  onMount(() => {
    measure();
    // ThemeStore repaints by rewriting its <style> element and root inline styles.
    const observer = new MutationObserver(measure);
    observer.observe(document.head, { childList: true, subtree: true, characterData: true });
    observer.observe(document.documentElement, { attributes: true });
    // Theme colours morph through registered custom properties (app.css), so
    // measure again once each transition settles.
    document.documentElement.addEventListener("transitionend", measure);
    return () => {
      observer.disconnect();
      document.documentElement.removeEventListener("transitionend", measure);
    };
  });
</script>

<div class="w-[26rem] rounded-xl p-5 flex flex-col gap-4 bg-brand-main text-brand-text-primary">
  <div bind:this={probe} class="hidden"></div>

  <div class="flex items-center gap-3">
    {#if fixture}
      <img
        src={artworkFixtureCoverUrl(fixture)}
        alt={fixture.name}
        class="w-14 h-14 rounded-md border border-brand-border"
      />
    {/if}
    <p class="text-sm text-brand-text-secondary">
      {fixture ? `Cover: ${fixture.name}` : "No artwork"}
    </p>
  </div>

  <ul class="flex flex-col gap-2">
    {#each SAMPLES as sample (sample.variable)}
      {const ratio = $derived(ratios[sample.variable] ?? 0)}
      <li class="flex items-center justify-between gap-3">
        <span class="font-medium" style="color: var({sample.variable})">{sample.label}</span>
        <span class="text-sm tabular-nums text-brand-text-secondary">
          {formatNumber(ratio, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}:1 {ratio >=
          MIN_CONTRAST
            ? "✓"
            : `✗ (needs ${MIN_CONTRAST}:1)`}
        </span>
      </li>
    {/each}
  </ul>
  <p class="text-xs text-brand-text-secondary">
    Measured from the page. After a toolbar change the numbers can show the previous theme for a few
    seconds, until its colours finish fading. Unit tests check the 4.5:1 minimum for every cover.
  </p>

  <div class="flex items-center gap-3">
    <button
      type="button"
      class="px-3 py-1.5 rounded-md bg-brand-accent text-brand-accent-contrast text-sm"
      onclick={() => (shown = !shown)}
    >
      Toggle panel
    </button>
    <button
      type="button"
      class="px-3 py-1.5 rounded-md border border-brand-border text-sm {pulsing
        ? 'anim-heart-pulse'
        : ''}"
      onclick={() => (pulsing = true)}
      onanimationend={() => (pulsing = false)}
    >
      Pulse
    </button>
  </div>
  {#if shown}
    <p transition:fly={{ x: 40, duration: 300 }} class="text-sm text-brand-text-secondary">
      Slides in, or fades under reduced motion.
    </p>
  {/if}
</div>
