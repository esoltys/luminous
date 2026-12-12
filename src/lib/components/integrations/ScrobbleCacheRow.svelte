<!--
  @component
  The offline scrobble cache under a scrobbler's enable toggle: pending count, last flush
  message or error, and the Flush button. Shared by the ListenBrainz and Last.fm panels, which
  differ only in their i18n prefix, pending count and when Flush is unavailable.
-->
<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { scrobblerStore } from "../../stores/scrobbler.svelte";
  import Button from "../Button.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";

  interface Props {
    /** Locale namespace holding `cacheEmpty`, `cachePending`, `cacheDesc` and `syncNowBtn`. */
    prefix: "listenbrainz" | "lastfm";
    pendingCount: number;
    /** Extra reasons Flush can't run (e.g. no token), on top of "empty" and "already flushing". */
    flushBlocked?: boolean;
  }

  let { prefix, pendingCount, flushBlocked = false }: Props = $props();
</script>

<div class="settings-inset flex flex-wrap items-center justify-between gap-3">
  <div class="flex flex-col gap-0.5 min-w-0">
    <div class="flex items-center gap-2">
      <span class="text-xs font-semibold text-brand-text-primary">
        {pendingCount === 0
          ? i18n.t(`${prefix}.cacheEmpty`)
          : i18n.plural(`${prefix}.cachePending`, pendingCount)}
      </span>
      {#if scrobblerStore.flushSuccessMessage}
        <span class="text-xs text-brand-text-primary font-medium">
          ({scrobblerStore.flushSuccessMessage})
        </span>
      {/if}
    </div>
    {#if scrobblerStore.lastError}
      <InlineMessage size="compact">{scrobblerStore.lastError}</InlineMessage>
    {:else}
      <p class="text-[11px] text-brand-text-secondary">{i18n.t(`${prefix}.cacheDesc`)}</p>
    {/if}
  </div>

  <Button
    onclick={() => scrobblerStore.flushCache()}
    disabled={scrobblerStore.isFlushing || pendingCount === 0 || flushBlocked}
    variant="secondary"
    size="sm"
  >
    <RefreshCw class="w-3.5 h-3.5 {scrobblerStore.isFlushing ? 'animate-spin' : ''}" />
    {i18n.t(`${prefix}.syncNowBtn`)}
  </Button>
</div>
