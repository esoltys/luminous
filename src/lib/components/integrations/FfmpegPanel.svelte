<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { ffmpegStore } from "../../stores/ffmpeg.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import { isWindows } from "../../platform";
  import Button from "../Button.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Input from "../Input.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";
  import { WarningIcon as AlertTriangle } from "phosphor-svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import { FolderOpenIcon as FolderOpen } from "phosphor-svelte";
  import { siFfmpeg } from "simple-icons";

  let ffmpegCustomPath = $state("");
  let isRecheckingFfmpeg = $state(false);
  async function handleFfmpegCustomPathChange() {
    await invoke("set_app_setting", { key: "ffmpeg_path", value: ffmpegCustomPath.trim() });
    await ffmpegStore.refresh();
  }

  async function handleBrowseFfmpegPath() {
    const selected = await open({
      multiple: false,
      title: i18n.t("ffmpeg.browseBtn"),
      filters: isWindows
        ? [{ name: i18n.t("settings.ffmpegExecutableFilter"), extensions: ["exe"] }]
        : undefined,
    });
    if (selected && typeof selected === "string") {
      ffmpegCustomPath = selected;
      await handleFfmpegCustomPathChange();
    }
  }

  async function handleRecheckFfmpeg() {
    isRecheckingFfmpeg = true;
    try {
      await ffmpegStore.refresh();
    } finally {
      isRecheckingFfmpeg = false;
    }
  }
  onMount(async () => {
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      ffmpegCustomPath = settings?.ffmpeg_path ?? "";
    } catch (e) {
      console.error("Failed to load FFmpeg path on mount:", e);
    }
  });
</script>

<div class="space-y-4">
  <div class="pb-3 flex justify-between items-center">
    <div class="flex items-center gap-3">
      <div
        class="w-9 h-9 shrink-0 rounded-lg bg-brand-accent/15 text-brand-accent-text flex items-center justify-center"
      >
        <svg viewBox="0 0 24 24" class="w-5 h-5" fill="currentColor" role="img" aria-label="FFmpeg">
          <path d={siFfmpeg.path} />
        </svg>
      </div>
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("ffmpeg.integrationTitle")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          <LinkButton tone="accent" onclick={() => openExternalUrl("https://ffmpeg.org")}>
            FFmpeg
          </LinkButton>
          {i18n.t("ffmpeg.integrationDesc")}
        </p>
      </div>
    </div>
  </div>

  <div class="flex flex-col gap-1.5">
    <label for="ffmpeg-custom-path-input" class="label-field text-brand-text-secondary">
      {i18n.t("ffmpeg.customPathLabel")}
    </label>
    <div class="flex items-center gap-2">
      <div class="max-w-md flex-1">
        <Input
          id="ffmpeg-custom-path-input"
          type="text"
          bind:value={ffmpegCustomPath}
          onchange={handleFfmpegCustomPathChange}
          placeholder={i18n.t(
            isWindows ? "ffmpeg.customPathPlaceholder" : "ffmpeg.customPathPlaceholderLinux",
          )}
          class="w-full"
        />
      </div>
      <Button onclick={handleBrowseFfmpegPath} variant="secondary" size="sm">
        <FolderOpen class="w-4 h-4" />
        {i18n.t("ffmpeg.browseBtn")}
      </Button>
    </div>

    <div class="flex items-center gap-2 text-xs font-medium pt-1">
      {#if ffmpegStore.available}
        <Check class="w-3.5 h-3.5 text-brand-accent-text shrink-0" />
        <span class="text-brand-accent-text min-w-0 wrap-anywhere">
          {ffmpegStore.version
            ? i18n.t("ffmpeg.foundWithVersion", {
                path: ffmpegStore.path ?? "",
                version: ffmpegStore.version,
              })
            : i18n.t("ffmpeg.foundAt", { path: ffmpegStore.path ?? "" })}
        </span>
      {:else}
        <AlertTriangle class="w-3.5 h-3.5 text-brand-text-primary shrink-0" />
        <span class="text-brand-text-secondary">{i18n.t("ffmpeg.notFound")}</span>
      {/if}
      <IconActionButton
        variant="ghost"
        size="sm"
        onclick={handleRecheckFfmpeg}
        disabled={isRecheckingFfmpeg}
        class="ms-1"
        title={i18n.t("ffmpeg.recheckTooltip")}
      >
        {#snippet icon()}
          <RefreshCw class="w-3.5 h-3.5 {isRecheckingFfmpeg ? 'animate-spin' : ''}" />
        {/snippet}
      </IconActionButton>
    </div>
  </div>
</div>
