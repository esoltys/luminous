<!--
  @component
  One titled group inside a `SettingsDetailModal`. Sections after the first get a 1px top rule.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, children }: { title: string; children: Snippet } = $props();
</script>

<section
  class="flex flex-col gap-3 not-first:border-t not-first:border-brand-border/40 not-first:pt-5"
>
  <h3 class="label-heading text-brand-text-secondary">{title}</h3>
  {@render children()}
</section>
