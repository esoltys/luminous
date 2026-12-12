<!--
  @component
  A password-style `Input` with a show/hide eye button inside the field, for API keys, tokens and
  secrets. It owns the shown/hidden state; pass the labels for the two states. Everything else
  (`id`, `value`, `oninput`, `placeholder`, `surface`) goes to the underlying `Input`.
-->
<script lang="ts">
  import type { ComponentProps } from "svelte";
  import { EyeIcon as Eye, EyeSlashIcon as EyeOff } from "phosphor-svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import Input from "./Input.svelte";

  type Props = Omit<ComponentProps<typeof Input>, "type" | "trailing" | "class"> & {
    /** Accessible name of the eye button while the secret is hidden. */
    showLabel: string;
    /** Accessible name of the eye button while the secret is shown. */
    hideLabel: string;
    /** Classes for the positioning wrapper (width). */
    wrapperClass?: string;
  };

  let {
    value = $bindable(""),
    showLabel,
    hideLabel,
    wrapperClass = "relative flex-1 max-w-md",
    ...rest
  }: Props = $props();

  let shown = $state(false);
</script>

<div class={wrapperClass}>
  <Input {...rest} bind:value type={shown ? "text" : "password"} class="w-full pe-10" />
  <IconActionButton
    variant="ghost"
    size="sm"
    onclick={() => (shown = !shown)}
    class="absolute end-2 top-1/2 -translate-y-1/2"
    title={shown ? hideLabel : showLabel}
  >
    {#snippet icon()}
      {#if shown}
        <EyeOff class="w-4 h-4" />
      {:else}
        <Eye class="w-4 h-4" />
      {/if}
    {/snippet}
  </IconActionButton>
</div>
