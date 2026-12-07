<script lang="ts">
  /**
   * Storybook-only page: Luminous's typography system — bundled font families
   * (Expose for headings, Fira Sans for body/UI), semantic label utilities from
   * src/app.css, the Tailwind type scale with live computed metrics, and the
   * app's typographic conventions.
   */
  import { onMount } from "svelte";
  import { TOKENS } from "../tokens/dtcg";

  const headingToken = TOKENS.find((t) => t.path === "font.heading");

  interface FontWeightSpecimen {
    label: string;
    weightClass: string;
    italic?: boolean;
    weightValue: string;
    sample: string;
  }

  const BODY_WEIGHTS: FontWeightSpecimen[] = [
    {
      label: "400 Regular",
      weightClass: "font-normal",
      weightValue: "400",
      sample: "Your personal home for the music you already own — àéîôùç — Музыка",
    },
    {
      label: "400 Italic",
      weightClass: "font-normal italic",
      weightValue: "400 italic",
      sample: "Remastered 24-bit release — live in Montréal — Альбом",
    },
    {
      label: "500 Medium",
      weightClass: "font-medium",
      weightValue: "500",
      sample: "Library scan complete · 1,248 tracks indexed",
    },
    {
      label: "600 SemiBold",
      weightClass: "font-semibold",
      weightValue: "600",
      sample: "Recently added · Top artists this month",
    },
    {
      label: "700 Bold",
      weightClass: "font-bold",
      weightValue: "700",
      sample: "Now playing · Lossless audio pipeline",
    },
  ];

  interface UtilitySpecimen {
    name: string;
    className: string;
    definition: string;
    role: string;
    sample: string;
  }

  const LABEL_UTILITIES: UtilitySpecimen[] = [
    {
      name: ".label-field",
      className: "label-field text-brand-text-secondary",
      definition: "text-xs font-medium",
      role: "Form-field labels",
      sample: "ReplayGain mode",
    },
    {
      name: ".label-heading",
      className: "label-heading text-brand-text-secondary",
      definition: "text-xs font-semibold",
      role: "Section headings and table column headers",
      sample: "Audio output & pipeline",
    },
    {
      name: ".label-small",
      className: "label-small chip-neutral px-2 py-0.5 rounded-full inline-block",
      definition: "text-[11px] font-semibold",
      role: "Chips, captions and micro-labels (11px legibility floor)",
      sample: "Smart playlist",
    },
    {
      name: ".code-caps",
      className: "label-small code-caps chip-neutral px-2 py-0.5 rounded-sm inline-block",
      definition: "all-caps text-transform",
      role: "Sanctioned all-caps for data codes and abbreviations only (formats, locales, hex)",
      sample: "flac · en-ca",
    },
  ];

  interface ScaleStep {
    token: string;
    className: string;
    role: string;
    sample: string;
  }

  const TYPE_SCALE: ScaleStep[] = [
    {
      token: "text-[11px]",
      className: "text-[11px] font-semibold",
      role: "Minimum legible micro-label / badge",
      sample: "24-bit / 96 kHz",
    },
    {
      token: "text-xs",
      className: "text-xs",
      role: "Field labels, table headers, secondary metadata",
      sample: "12 tracks · 48 min",
    },
    {
      token: "text-sm",
      className: "text-sm",
      role: "Primary UI controls, track rows, settings descriptions",
      sample: "Boards of Canada — Music Has the Right to Children",
    },
    {
      token: "text-base",
      className: "text-base font-medium",
      role: "Card titles, modal lead copy",
      sample: "Dynamic Artwork Theme",
    },
    {
      token: "text-lg",
      className: "text-lg font-semibold",
      role: "Section headings, dialog titles",
      sample: "Equalizer & Room Correction",
    },
    {
      token: "text-xl",
      className: "text-xl font-heading font-bold",
      role: "Sub-view headings",
      sample: "Recently Added",
    },
    {
      token: "text-2xl",
      className: "text-2xl font-heading font-bold",
      role: "View titles",
      sample: "Albums & Collections",
    },
    {
      token: "text-3xl",
      className: "text-3xl font-heading font-bold",
      role: "Detail & immersive hero titles",
      sample: "Luminous Music Player",
    },
  ];

  let scaleRefs = $state<Record<string, HTMLElement | null>>({});
  let metrics = $state<Record<string, { size: string; lineHeight: string }>>({});

  function measureScale() {
    const next: Record<string, { size: string; lineHeight: string }> = {};
    for (const step of TYPE_SCALE) {
      const el = scaleRefs[step.token];
      if (!el) continue;
      const cs = getComputedStyle(el);
      next[step.token] = { size: cs.fontSize, lineHeight: cs.lineHeight };
    }
    metrics = next;
  }

  onMount(() => {
    measureScale();
    void document.fonts?.ready.then(measureScale);
  });
</script>

<div class="w-[56rem] max-w-full p-5 flex flex-col gap-8 bg-brand-main text-brand-text-primary">
  <p class="text-sm text-brand-text-secondary">
    Typography sources: <code>src/lib/tokens/luminous.tokens.json</code> (<code>
      --font-heading
    </code>) and <code>src/app.css</code> (body stack and semantic label utilities). All specimens render
    live with the active Storybook theme and text direction.
  </p>

  <section class="flex flex-col gap-4">
    <div>
      <h2 class="text-lg font-heading font-bold">Font families</h2>
      <p class="text-sm text-brand-text-secondary">
        Two bundled typefaces cover all UI text: <strong>Expose</strong> (700) for display headings
        and
        <strong>Fira Sans</strong> (400–700) for body, controls, and non-Latin fallback.
      </p>
    </div>

    <div class="grid gap-4 sm:grid-cols-2">
      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-2">
        <div class="flex items-baseline justify-between gap-2">
          <span class="label-heading text-brand-text-secondary">Heading (font-heading)</span>
          <code class="text-xs text-brand-text-secondary">
            {headingToken?.themeVar ?? "--font-heading"}
          </code>
        </div>
        <p class="text-2xl font-heading font-bold">Luminous Music Player</p>
        <p class="text-lg font-heading font-bold text-brand-text-secondary">
          ÀÉÎÔÙÇ · Музыкальная библиотека
        </p>
        <code class="text-xs text-brand-text-secondary break-words">
          {headingToken?.css ?? '"Expose", "Fira Sans", system-ui, -apple-system, sans-serif'}
        </code>
      </div>

      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-2">
        <div class="flex items-baseline justify-between gap-2">
          <span class="label-heading text-brand-text-secondary">Body &amp; UI (default)</span>
          <code class="text-xs text-brand-text-secondary">body</code>
        </div>
        <p class="text-2xl font-normal">Fira Sans</p>
        <p class="text-sm text-brand-text-secondary">
          Bundled subsets: Latin, Latin Extended, Cyrillic, and Cyrillic Extended.
        </p>
        <code class="text-xs text-brand-text-secondary break-words">
          "Fira Sans", system-ui, -apple-system, sans-serif
        </code>
      </div>
    </div>

    <table class="w-full text-sm border-collapse">
      <thead>
        <tr class="text-left text-brand-text-secondary border-b border-brand-border">
          <th class="label-heading py-2 pr-3 w-36">Weight</th>
          <th class="label-heading py-2">Fira Sans specimen</th>
        </tr>
      </thead>
      <tbody>
        {#each BODY_WEIGHTS as row (row.label)}
          <tr class="border-b border-brand-border">
            <td class="py-2 pr-3 text-brand-text-secondary tabular-nums">{row.label}</td>
            <td class="py-2 {row.weightClass}">{row.sample}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Semantic label &amp; code utilities</h2>
      <p class="text-sm text-brand-text-secondary">
        Defined in <code>src/app.css</code>. Labels stay sentence case; hierarchy comes from size,
        weight, and primary-vs-secondary colour, never uppercase or letter-spacing.
      </p>
    </div>

    <table class="w-full text-sm border-collapse">
      <thead>
        <tr class="text-left text-brand-text-secondary border-b border-brand-border">
          <th class="label-heading py-2 pr-3">Utility</th>
          <th class="label-heading py-2 pr-3">Role</th>
          <th class="label-heading py-2 pr-3">Definition</th>
          <th class="label-heading py-2">Specimen</th>
        </tr>
      </thead>
      <tbody>
        {#each LABEL_UTILITIES as util (util.name)}
          <tr class="align-middle border-b border-brand-border">
            <td class="py-2.5 pr-3"><code class="text-xs">{util.name}</code></td>
            <td class="py-2.5 pr-3 text-brand-text-secondary">{util.role}</td>
            <td class="py-2.5 pr-3"><code class="text-xs">{util.definition}</code></td>
            <td class="py-2.5"><span class={util.className}>{util.sample}</span></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="flex flex-col gap-3">
    <div>
      <h2 class="text-lg font-heading font-bold">Type scale</h2>
      <p class="text-sm text-brand-text-secondary">
        Live computed <code>font-size</code> and <code>line-height</code> read from the rendered specimens.
      </p>
    </div>

    <table class="w-full text-sm border-collapse">
      <thead>
        <tr class="text-left text-brand-text-secondary border-b border-brand-border">
          <th class="label-heading py-2 pr-3 w-28">Class</th>
          <th class="label-heading py-2 pr-3 w-36">Computed</th>
          <th class="label-heading py-2 pr-3 w-56">Role</th>
          <th class="label-heading py-2">Specimen</th>
        </tr>
      </thead>
      <tbody>
        {#each TYPE_SCALE as step (step.token)}
          {@const m = metrics[step.token]}
          <tr class="align-baseline border-b border-brand-border">
            <td class="py-2.5 pr-3"><code class="text-xs">{step.token}</code></td>
            <td class="py-2.5 pr-3 text-xs text-brand-text-secondary tabular-nums">
              {m ? `${m.size} / ${m.lineHeight}` : "—"}
            </td>
            <td class="py-2.5 pr-3 text-brand-text-secondary">{step.role}</td>
            <td class="py-2.5">
              <span bind:this={scaleRefs[step.token]} class={step.className}>{step.sample}</span>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section class="flex flex-col gap-3">
    <h2 class="text-lg font-heading font-bold">Conventions</h2>
    <div class="grid gap-4 sm:grid-cols-3">
      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-1.5">
        <span class="label-heading text-brand-text-secondary">Sentence case</span>
        <p class="text-sm">
          Headings and labels use sentence case (enforced by <code>no-uppercase-label</code>).
          Reserve
          <code>code-caps</code> for data codes such as <code>flac</code> or <code>en-ca</code>.
        </p>
      </div>
      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-1.5">
        <span class="label-heading text-brand-text-secondary">Full-strength text</span>
        <p class="text-sm">
          Readable copy uses <code>text-brand-text-primary</code> or
          <code>text-brand-text-secondary</code>
          without alpha modifiers (<code>lint:text-alpha</code>) to preserve 4.5:1 contrast.
        </p>
      </div>
      <div class="p-4 rounded-lg bg-brand-sidebar border border-brand-border flex flex-col gap-1.5">
        <span class="label-heading text-brand-text-secondary">Tabular numerals</span>
        <p class="text-sm tabular-nums">
          Use <code>tabular-nums</code> for durations, counts, and readouts so columns stay aligned:
          <span class="block mt-1 text-brand-text-secondary">03:42 · 04:18 · 1,248 tracks</span>
        </p>
      </div>
    </div>
  </section>
</div>
