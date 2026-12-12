<!--
  @component
  The "Change cover art…" and "Reset cover art" rows shared by every context menu whose subject can
  have custom cover art (#2748). Reset shows only while custom art is set. Both rows close the menu
  first: the picker and the reset run after it is gone.
-->
<script lang="ts">
  import { ImageIcon, ArrowCounterClockwiseIcon } from "phosphor-svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import type { CoverTarget } from "../types/coverTarget";
  import ContextMenuItem from "./ContextMenuItem.svelte";

  let { target, onClose }: { target: CoverTarget; onClose: () => void } = $props();

  // Whether custom art is set is the backend's to say (albums keep it on their songs).
  let hasCustom = $state(false);
  $effect(() => {
    let cancelled = false;
    customCoversStore
      .currentFilename(target)
      .then((filename) => {
        if (!cancelled) hasCustom = filename !== null;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  // `target` is read before `onClose()`: closing the menu unmounts the parent that supplies it, and
  // a prop read after that is undefined (the command then fails with "missing required key target").
  function change() {
    const chosen = target;
    onClose();
    void customCoversStore.chooseAndSet(chosen);
  }

  function reset() {
    const chosen = target;
    onClose();
    void customCoversStore.reset(chosen);
  }
</script>

<ContextMenuItem
  icon={ImageIcon}
  label={i18n.t("coverArt.change", {}, "Change cover art…")}
  onclick={change}
/>
{#if hasCustom}
  <ContextMenuItem
    icon={ArrowCounterClockwiseIcon}
    label={i18n.t("coverArt.reset", {}, "Reset cover art")}
    onclick={reset}
  />
{/if}
