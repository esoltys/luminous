<script lang="ts">
  /**
   * Storybook-only page: Luminous's layout system — window-size breakpoint tiers
   * (luminous.tokens.json + constants.ts), container-query guidance, PlayerBar dock
   * clearance utilities, and acrylic/glass surface materials from src/app.css.
   */
  import { onMount } from "svelte";
  import {
    BREAKPOINT_DOCK_SPECTRUM_PX,
    BREAKPOINT_EXPANDED_PX,
    BREAKPOINT_MEDIUM_PX,
    BREAKPOINT_NARROW_PX,
    BREAKPOINT_RIGHT_PANEL_PX,
    HEIGHT_BREAKPOINT_MINIMAL_PX,
    HEIGHT_BREAKPOINT_PINNED_HEADER_PX,
    HEIGHT_BREAKPOINT_SHORT_PX,
    PLAYER_DOCK_CLEARANCE_PX,
    PLAYER_DOCK_CONTENT_RESERVE_PX,
    PLAYER_DOCK_HEIGHT_PX,
  } from "../constants";
  import { TOKENS } from "../tokens/dtcg";

  const breakpointTokens = TOKENS.filter((t) => t.group === "breakpoint");

  const WIDTH_TIERS = [
    {
      token: "breakpoint.xs",
      constant: "BREAKPOINT_NARROW_PX",
      px: BREAKPOINT_NARROW_PX,
      role: "Previous button and immersive cover size appear",
    },
    {
      token: "breakpoint.sm",
      constant: "BREAKPOINT_MEDIUM_PX",
      px: BREAKPOINT_MEDIUM_PX,
      role: "Leaves compact mode; full PlayerBar + icon-rail sidebar",
    },
    {
      token: "breakpoint.md",
      constant: "BREAKPOINT_RIGHT_PANEL_PX",
      px: BREAKPOINT_RIGHT_PANEL_PX,
      role: "Right panel and playbar extras appear",
    },
    {
      token: "breakpoint.lg",
      constant: "BREAKPOINT_EXPANDED_PX",
      px: BREAKPOINT_EXPANDED_PX,
      role: "Full expanded sidebar",
    },
    {
      token: "JS only",
      constant: "BREAKPOINT_DOCK_SPECTRUM_PX",
      px: BREAKPOINT_DOCK_SPECTRUM_PX,
      role: "PlayerBar live spectrum appears",
    },
  ] as const;

  const HEIGHT_TIERS = [
    {
      constant: "HEIGHT_BREAKPOINT_MINIMAL_PX",
      px: HEIGHT_BREAKPOINT_MINIMAL_PX,
      role: "Collapses to PlayerBar-only miniplayer",
    },
    {
      constant: "HEIGHT_BREAKPOINT_SHORT_PX",
      px: HEIGHT_BREAKPOINT_SHORT_PX,
      role: "Compacts Album/Artist hero and collection headers",
    },
    {
      constant: "HEIGHT_BREAKPOINT_PINNED_HEADER_PX",
      px: HEIGHT_BREAKPOINT_PINNED_HEADER_PX,
      role: "Shrinks pinned playlist headers so the song table keeps room",
    },
  ] as const;

  let viewport = $state({ width: 0, height: 0 });

  const activeTier = $derived(
    viewport.width >= BREAKPOINT_EXPANDED_PX
      ? "expanded"
      : viewport.width >= BREAKPOINT_MEDIUM_PX
        ? "medium"
        : "compact",
  );

  function readViewport() {
    viewport = { width: window.innerWidth, height: window.innerHeight };
  }

  onMount(() => {
    readViewport();
    window.addEventListener("resize", readViewport);
    return () => window.removeEventListener("resize", readViewport);
  });
</script>

<div class="w-[56rem] max-w-full p-5 flex flex-col gap-8 bg-brand-main text-brand-text-primary">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <p class="text-sm text-brand-text-secondary">
      Layout sources: <code>src/lib/tokens/luminous.tokens.json</code> (
      {breakpointTokens.length} breakpoint tokens), <code>src/lib/constants.ts</code>, and
      <code>src/app.css</code>. Resize the Storybook <strong>Viewport</strong> toolbar to watch the active
      tier update.
    </p>
    <span class="label-small chip-neutral px-2.5 py-1 rounded-full tabular-nums">
      {viewport.width} × {viewport.height} px · {activeTier}
    </span>
  </div>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Window breakpoints (app shell only)</h2>
      <p class="text-sm text-brand-text-secondary">
        Viewport tiers govern the app shell only. Components inside the shell respond to their own
        space via Tailwind container queries (<code>@container</code> with <code>@sm</code> /
        <code>@3xl</code>).
      </p>
    </div>

    <table class="w-full text-sm border-collapse">
      <thead>
        <tr class="text-left text-brand-text-secondary border-b border-brand-border">
          <th class="label-heading py-2 pr-3">Token</th>
          <th class="label-heading py-2 pr-3">Constant</th>
          <th class="label-heading py-2 pr-3 w-24">Threshold</th>
          <th class="label-heading py-2">Decision</th>
        </tr>
      </thead>
      <tbody>
        {#each WIDTH_TIERS as row (row.constant)}
          <tr class="align-top border-b border-brand-border">
            <td class="py-2 pr-3"><code class="text-xs">{row.token}</code></td>
            <td class="py-2 pr-3"><code class="text-xs">{row.constant}</code></td>
            <td class="py-2 pr-3 tabular-nums text-brand-text-secondary">{row.px} px</td>
            <td class="py-2 text-brand-text-secondary">{row.role}</td>
          </tr>
        {/each}
      </tbody>
    </table>

    <table class="w-full text-sm border-collapse">
      <thead>
        <tr class="text-left text-brand-text-secondary border-b border-brand-border">
          <th class="label-heading py-2 pr-3">Height constant</th>
          <th class="label-heading py-2 pr-3 w-24">Threshold</th>
          <th class="label-heading py-2">Decision</th>
        </tr>
      </thead>
      <tbody>
        {#each HEIGHT_TIERS as row (row.constant)}
          <tr class="align-top border-b border-brand-border">
            <td class="py-2 pr-3"><code class="text-xs">{row.constant}</code></td>
            <td class="py-2 pr-3 tabular-nums text-brand-text-secondary">{row.px} px</td>
            <td class="py-2 text-brand-text-secondary">{row.role}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Container queries &amp; dock clearance</h2>
      <p class="text-sm text-brand-text-secondary">
        Scrollable views use <code>pb-dock</code> and bottom-anchored toolbars use
        <code>bottom-dock</code> (<code>--dock-content-inset</code>) to clear the
        {PLAYER_DOCK_HEIGHT_PX}px floating PlayerBar ({PLAYER_DOCK_CLEARANCE_PX}px clearance,
        {PLAYER_DOCK_CONTENT_RESERVE_PX}px total reserve).
      </p>
    </div>

    <div class="@container p-4 rounded-lg bg-brand-sidebar border border-brand-border">
      <div class="flex flex-col @sm:flex-row @sm:items-center @sm:justify-between gap-2">
        <span class="label-heading text-brand-text-secondary">@container preview</span>
        <span class="text-xs text-brand-text-secondary">
          Stacks vertically below <code>@sm</code> and aligns horizontally at <code>@sm</code>+
        </span>
      </div>
    </div>
  </section>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Surface materials</h2>
      <p class="text-sm text-brand-text-secondary">
        Translucent chrome uses <code>.acrylic-chrome</code> or <code>.glass-surface</code>; headers
        over already-blurred artwork use <code>.acrylic-chrome-tint</code>; menus and popovers stay
        opaque with <code>.float-surface</code>.
      </p>
    </div>

    <div class="relative p-4 rounded-lg border border-brand-border overflow-hidden bg-brand-main">
      <div
        class="absolute inset-0 bg-gradient-to-r from-brand-accent/25 via-transparent to-brand-accent/25 pointer-events-none"
        aria-hidden="true"
      ></div>
      <div class="relative grid gap-3 sm:grid-cols-4">
        <div class="acrylic-chrome p-3 rounded-lg border border-brand-border">
          <code class="text-xs block">.acrylic-chrome</code>
          <span class="text-xs text-brand-text-secondary">Blurred &amp; saturated chrome</span>
        </div>
        <div class="acrylic-chrome-tint p-3 rounded-lg border border-brand-border">
          <code class="text-xs block">.acrylic-chrome-tint</code>
          <span class="text-xs text-brand-text-secondary">Tint only, no backdrop-filter</span>
        </div>
        <div class="glass-surface bg-brand-sidebar p-3 rounded-lg border">
          <code class="text-xs block">.glass-surface</code>
          <span class="text-xs text-brand-text-secondary">Sidebar &amp; playerbar glass</span>
        </div>
        <div class="float-surface p-3 rounded-lg border border-brand-border">
          <code class="text-xs block">.float-surface</code>
          <span class="text-xs text-brand-text-secondary">Opaque menus &amp; popovers</span>
        </div>
      </div>
    </div>
  </section>
</div>
