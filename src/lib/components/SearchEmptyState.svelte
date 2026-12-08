<script lang="ts">
  import type { Component } from "svelte";
  import { FunnelXIcon as FilterX } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import Button from "./Button.svelte";
  import EmptyState from "./EmptyState.svelte";

  interface Props {
    icon: Component<{ class?: string }>;
    title: string;
    matchQueryText: string;
    query: string;
    onReset: () => void;
  }

  let { icon, title, matchQueryText, query, onReset }: Props = $props();
</script>

<EmptyState card {icon} {title}>
  <p class="text-xs text-brand-text-secondary mb-4 text-pretty">
    {matchQueryText}
    <code class="bg-brand-sidebar px-1 py-0.5 rounded font-mono text-brand-accent-text">
      {query}
    </code>
  </p>
  <Button onclick={onReset} variant="primary" size="sm">
    <FilterX class="w-3.5 h-3.5" />
    {i18n.t("collection.resetSearchFilters")}
  </Button>
</EmptyState>
