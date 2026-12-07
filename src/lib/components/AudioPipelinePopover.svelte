<script lang="ts">
  import { playerStore } from "../stores/player.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import Popover from "./Popover.svelte";
  import AudioPipelineStages from "./AudioPipelineStages.svelte";
  import { PulseIcon as Activity } from "phosphor-svelte";
  import X from "./XIcon.svelte";

  interface Props {
    isOpen: boolean;
    anchorEl: HTMLElement | null;
    onClose: () => void;
  }

  let { isOpen, anchorEl, onClose }: Props = $props();
</script>

{#if isOpen && anchorEl}
  <Popover
    anchor={anchorEl}
    placement="top"
    widthPx={380}
    minSpacePx={260}
    zClass="z-[100]"
    title={i18n.t("audioPipeline.title", {}, "Audio pipeline")}
    {onClose}
  >
    <!-- Header -->
    <div
      class="flex items-center justify-between px-4 py-3 border-b border-brand-border/40 bg-brand-main/50"
    >
      <div class="flex items-center gap-2">
        <Activity class="w-4 h-4 text-brand-text-primary" />
        <h2 class="label-heading text-brand-text-primary">
          {i18n.t("audioPipeline.title", {}, "Audio pipeline")}
        </h2>
      </div>

      <button
        type="button"
        onclick={onClose}
        class="p-1 rounded-md text-brand-text-primary hover:bg-brand-border/40 transition-colors"
        title={i18n.t("audioPipeline.close", {}, "Close audio pipeline")}
        aria-label={i18n.t("audioPipeline.close", {}, "Close audio pipeline")}
      >
        <X class="w-3.5 h-3.5" />
      </button>
    </div>

    <!-- Body -->
    <div class="p-4">
      <AudioPipelineStages pipeline={playerStore.audioPipeline} />
    </div>
  </Popover>
{/if}
