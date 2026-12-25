<!--
  @component
  A status as an icon plus words (never colour alone): filled check for `ok`, hollow circle for
  `off`, warning for `attention`. A status with an `onclick` is a link. Shared by the overview cards and by status lines inside detail modals.
-->
<script lang="ts">
  import {
    CheckCircleIcon as CheckCircle,
    CircleIcon as Circle,
    WarningIcon as Warning,
  } from "phosphor-svelte";
  import type { SettingsCardStatus } from "./settingsCards";

  let { status, class: className = "" }: { status: SettingsCardStatus; class?: string } = $props();
</script>

<div
  class="flex items-center gap-1.5 text-xs min-w-0 {status.kind === 'off'
    ? 'text-brand-text-secondary'
    : 'text-brand-text-primary'} {className}"
  data-status-kind={status.kind}
>
  {#if status.kind === "ok"}
    <CheckCircle weight="fill" class="w-4 h-4 shrink-0 text-brand-accent-text" aria-hidden="true" />
  {:else if status.kind === "off"}
    <Circle class="w-4 h-4 shrink-0" aria-hidden="true" />
  {:else}
    <Warning weight="duotone" class="w-4 h-4 shrink-0" aria-hidden="true" />
  {/if}
  {#if status.onclick}
    <!-- Above the stretched button of the card it sits on (see `CardShell`). -->
    <button
      type="button"
      class="relative z-10 min-w-0 min-h-6 break-words text-start text-brand-accent-text underline underline-offset-2 cursor-pointer"
      onclick={status.onclick}
    >
      {status.text}
    </button>
  {:else}
    <span class="min-w-0 break-words">{status.text}</span>
  {/if}
</div>
