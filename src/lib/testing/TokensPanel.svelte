<script lang="ts">
  /**
   * Storybook-only page: every design token (src/lib/tokens/luminous.tokens.json)
   * with its role, its value in the token file, its live value read back from the
   * page and, for colours with a contract, the live contrast it keeps. Live
   * values follow the theme toolbar, so the page shows what ThemeStore painted.
   */
  import { onMount } from "svelte";
  import { calculateContrastRatio } from "../utils/colorUtils";
  import { formatNumber } from "../stores/i18n.svelte";
  import { TOKENS, type DesignToken } from "../tokens/dtcg";

  /**
   * Titles and usage notes for the groups the token file has, in page order
   * (colour first, as the most used). Any other group follows, under its key.
   */
  const GROUP_INFO: Record<string, { title: string; note?: string }> = {
    color: {
      title: "Colour",
      note: "Use as Tailwind classes (bg-brand-main, text-brand-accent-text). Runtime colours are rewritten by ThemeStore on every theme change; the token file holds their first-paint value.",
    },
    breakpoint: {
      title: "Breakpoints",
      note: "Window-size tiers behind the xs: sm: md: lg: prefixes; BREAKPOINT_*_PX in constants.ts mirrors them.",
    },
    font: { title: "Typography", note: "font-heading, for view titles." },
    motion: { title: "Motion" },
  };

  /** Every group in the token file: the known ones in GROUP_INFO order, then the rest. */
  const GROUPS = [...new Set([...Object.keys(GROUP_INFO), ...TOKENS.map((t) => t.group)])]
    .filter((key) => TOKENS.some((t) => t.group === key))
    .map((key) => ({
      key,
      title: GROUP_INFO[key]?.title ?? key,
      note: GROUP_INFO[key]?.note,
      tokens: TOKENS.filter((t) => t.group === key),
    }));

  /** The variable that holds a token's live value. */
  const liveVar = (t: DesignToken) => t.cssVar ?? t.themeVar;

  let probe: HTMLDivElement;
  let live = $state<Record<string, string>>({});

  // A colour as the browser paints it, as hex. Theme colours are opaque, so
  // rgb() channels are enough; anything else is shown as computed.
  function paintedColour(variable: string): string {
    probe.style.color = `var(${variable})`;
    const computed = getComputedStyle(probe).color;
    const channels = /^rgba?\(([\d.]+), ([\d.]+), ([\d.]+)\)$/.exec(computed);
    if (!channels) return computed;
    return `#${channels
      .slice(1)
      .map((v) => Math.round(Number(v)).toString(16).padStart(2, "0"))
      .join("")}`;
  }

  function measure() {
    const root = getComputedStyle(document.documentElement);
    live = Object.fromEntries(
      TOKENS.map((t) => {
        const variable = liveVar(t);
        if (!variable) return [t.path, ""];
        if (t.type === "color") return [t.path, paintedColour(variable)];
        // Tailwind only emits a theme variable a utility reads; breakpoints are
        // compiled into media queries and have none at runtime.
        return [t.path, root.getPropertyValue(variable).trim()];
      }),
    );
  }

  function contrast(t: DesignToken): number | undefined {
    if (!t.contract) return undefined;
    const fg = live[t.path];
    const bg = live[t.contract.against];
    if (!fg?.startsWith("#") || !bg?.startsWith("#")) return undefined;
    return calculateContrastRatio(fg, bg);
  }

  const formatRatio = (n: number) =>
    formatNumber(n, { minimumFractionDigits: 2, maximumFractionDigits: 2 });

  onMount(() => {
    measure();
    // ThemeStore repaints by rewriting its <style> element and root inline styles.
    const observer = new MutationObserver(measure);
    observer.observe(document.head, { childList: true, subtree: true, characterData: true });
    observer.observe(document.documentElement, { attributes: true });
    // Theme colours morph through registered custom properties, so measure
    // again once each transition settles.
    document.documentElement.addEventListener("transitionend", measure);
    return () => {
      observer.disconnect();
      document.documentElement.removeEventListener("transitionend", measure);
    };
  });
</script>

<div class="w-[56rem] max-w-full p-5 flex flex-col gap-8 bg-brand-main text-brand-text-primary">
  <div bind:this={probe} class="hidden"></div>
  <p class="text-sm text-brand-text-secondary">
    Source: <code>src/lib/tokens/luminous.tokens.json</code> (W3C DTCG), which generates
    <code>src/lib/styles/tokens.css</code>. Live values are read from the page, so they follow the
    Theme and Artwork toolbar controls; after a change they can lag until the colours finish fading.
  </p>

  {#each GROUPS as group (group.key)}
    <section class="flex flex-col gap-3">
      <h2 class="text-lg font-heading font-bold">{group.title}</h2>
      {#if group.note}
        <p class="text-sm text-brand-text-secondary">{group.note}</p>
      {/if}
      <table class="w-full text-sm border-collapse">
        <thead>
          <tr class="text-left text-brand-text-secondary border-b border-brand-border">
            <th class="label-heading py-2 pr-3">Token</th>
            <th class="label-heading py-2 pr-3">Role</th>
            <th class="label-heading py-2 pr-3">Token file</th>
            <th class="label-heading py-2">Live</th>
          </tr>
        </thead>
        <tbody>
          {#each group.tokens as token (token.path)}
            {const value = $derived(live[token.path])}
            {const measured = $derived(contrast(token))}
            <tr class="align-top border-b border-brand-border">
              <td class="py-2 pr-3">
                <div class="flex items-center gap-2">
                  {#if token.type === "color"}
                    <span
                      class="w-6 h-6 shrink-0 rounded border border-brand-border"
                      style="background: var({liveVar(token)})"
                    ></span>
                  {/if}
                  <div class="flex flex-col">
                    <span class="font-medium">{token.path}</span>
                    <code class="text-xs text-brand-text-secondary">
                      {token.themeVar ?? token.cssVar}
                    </code>
                  </div>
                </div>
              </td>
              <td class="py-2 pr-3 text-brand-text-secondary">
                {token.description ?? ""}
                {#if token.runtime}
                  <span class="block text-xs">Runtime: ThemeStore writes {token.cssVar}.</span>
                {/if}
              </td>
              <td class="py-2 pr-3"><code class="text-xs">{token.css}</code></td>
              <td class="py-2">
                <code class="text-xs">{value || "compile-time only"}</code>
                {#if token.contract}
                  <span class="block text-xs tabular-nums text-brand-text-secondary">
                    {#if measured === undefined}
                      Needs {token.contract.minContrast}:1 against {token.contract.against}
                    {:else}
                      {formatRatio(measured)}:1 against {token.contract.against}
                      {measured >= token.contract.minContrast
                        ? "✓"
                        : `✗ (needs ${token.contract.minContrast}:1)`}
                    {/if}
                  </span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/each}
</div>
