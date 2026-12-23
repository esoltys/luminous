<!--
  @component
  An inline error message. An expected failure (a backend `UserError`) explains
  itself; anything else reads as `failed`, with the raw text behind
  "Show details". Draws no box or icon of its own, and inherits the text size.
-->
<script lang="ts">
  import LinkButton from "./LinkButton.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { userErrorMessage } from "../utils/actionError";

  interface Props {
    /** Already translated: what couldn't be done. */
    failed: string;
    /** The error's own text, if there is one. */
    error?: string | null;
  }

  let { failed, error = null }: Props = $props();

  const expected = $derived(error ? userErrorMessage(error) : null);
  let open = $state(false);
</script>

<div class="min-w-0">
  <p>{expected ?? failed}</p>
  {#if error && !expected}
    <LinkButton tone="muted" inline aria-expanded={open} onclick={() => (open = !open)}>
      {i18n.t(open ? "common.hideDetails" : "common.showDetails")}
    </LinkButton>
    {#if open}
      <p class="break-words text-brand-text-secondary">{error}</p>
    {/if}
  {/if}
</div>
