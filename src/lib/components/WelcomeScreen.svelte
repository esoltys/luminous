<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { fade } from "../utils/motion";
  import { i18n } from "../stores/i18n.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { openerStore } from "../stores/opener.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { legalDocUrl } from "../locales";
  import { GlobeIcon as Globe } from "phosphor-svelte";
  import Button from "./Button.svelte";
  import LinkButton from "./LinkButton.svelte";
  import LanguageSelect from "./LanguageSelect.svelte";

  let { onDone }: { onDone: () => void } = $props();

  // The Music folder "Quick start" would add: undefined while the backend looks,
  // null when there is nothing to offer.
  let musicFolder = $state<string | null | undefined>(undefined);
  let busy = $state(false);

  onMount(async () => {
    musicFolder = await invoke<string | null>("quick_start_folder").catch((e) => {
      console.error("Failed to look for a Music folder:", e);
      return null;
    });
  });

  /** Runs one way of starting. The screen stays up if nothing was chosen. */
  async function start(choose: () => Promise<boolean>) {
    if (busy) return;
    busy = true;
    try {
      if (await choose()) onDone();
    } catch (e) {
      console.error("Failed to start from the welcome screen:", e);
      toastStore.show(String(e), "error");
    } finally {
      busy = false;
    }
  }

  async function quickStart(path: string) {
    await collectionStore.addDirectory(path);
    return true;
  }
</script>

<!-- The app's one true "welcome" moment — shown once, ever, on the very
     first launch, ahead of the rest of the shell. It offers the ways to
     start; taking one dismisses it. -->
<div
  class="fixed inset-0 z-[120] flex overflow-y-auto bg-brand-main select-none"
  transition:fade={{ duration: 200 }}
>
  <div class="m-auto flex w-full max-w-xl flex-col items-center px-6 py-8 text-center">
    <img src="app-icon.svg" alt="" class="w-16 h-16 mb-4 drop-shadow-md" />
    <h1 class="text-2xl font-heading font-bold text-brand-text-primary mb-1.5 text-balance">
      {i18n.t("welcome.title")}
    </h1>
    <p class="text-sm text-brand-text-secondary leading-relaxed text-balance">
      {i18n.t("welcome.subtitle")}
    </p>

    <!-- Held back until the Music folder check answers, so the main button
         never changes under the pointer; space is held meanwhile. -->
    <div
      class={[
        "mt-6 flex w-full flex-col items-center gap-6",
        musicFolder === undefined && "min-h-64",
      ]}
    >
      {#if musicFolder !== undefined}
        {#if musicFolder}
          <div class="flex w-full flex-col items-center gap-2">
            <Button
              onclick={() => start(() => quickStart(musicFolder!))}
              disabled={busy}
              variant="primary"
              size="md"
              class="min-w-60"
              aria-describedby="welcome-quick-start-folder"
            >
              {i18n.t("welcome.quickStart")}
            </Button>
            <p id="welcome-quick-start-folder" class="text-xs text-brand-text-secondary break-all">
              {i18n.t("welcome.quickStartFolder", { path: musicFolder })}
            </p>
          </div>
        {/if}

        <div
          class="w-full rounded-2xl border border-brand-border bg-brand-sidebar px-5 text-start divide-y divide-brand-border"
        >
          <div
            class="flex flex-wrap items-center gap-x-5 gap-y-3 py-4"
            role="group"
            aria-labelledby="welcome-add-folder"
          >
            <div class="min-w-48 flex-1">
              <h2 id="welcome-add-folder" class="text-sm font-semibold text-brand-text-primary">
                {i18n.t("welcome.addFolder")}
              </h2>
              <p class="mt-1 text-xs leading-relaxed text-brand-text-secondary">
                {i18n.t("welcome.addFolderHint")}
              </p>
            </div>
            <Button
              onclick={() => start(() => collectionStore.addDirectoryDialog())}
              disabled={busy}
              variant={musicFolder ? "secondary" : "primary"}
              size="sm"
            >
              {i18n.t("welcome.choose")}
            </Button>
          </div>
          <div
            class="flex flex-wrap items-center gap-x-5 gap-y-3 py-4"
            role="group"
            aria-labelledby="welcome-just-play"
          >
            <div class="min-w-48 flex-1">
              <h2 id="welcome-just-play" class="text-sm font-semibold text-brand-text-primary">
                {i18n.t("welcome.justPlay")}
              </h2>
              <p class="mt-1 text-xs leading-relaxed text-brand-text-secondary">
                {i18n.t("welcome.justPlayHint")}
              </p>
            </div>
            <div class="flex gap-2">
              <Button
                onclick={() => start(() => openerStore.openFileDialog())}
                disabled={busy}
                variant="secondary"
                size="sm"
              >
                {i18n.t("welcome.files")}
              </Button>
              <Button
                onclick={() => start(() => openerStore.openFolderDialog())}
                disabled={busy}
                variant="secondary"
                size="sm"
              >
                {i18n.t("welcome.folder")}
              </Button>
            </div>
          </div>
        </div>
      {/if}
    </div>

    <!-- First-run language choice: the OS language is applied on first launch (see
         i18n.init), and this is the way out when that guess is wrong. Native names, so
         it stays readable whatever language is showing. -->
    <label class="mt-5 flex items-center gap-2 text-brand-text-secondary">
      <Globe class="w-4 h-4 shrink-0" aria-hidden="true" />
      <span class="sr-only">{i18n.t("welcome.language")}</span>
      <LanguageSelect
        class="bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
      />
    </label>
    <p class="text-xs text-brand-text-secondary mt-4 leading-relaxed text-balance">
      {i18n.t("welcome.legalPrefix")}
      <LinkButton
        tone="muted"
        onclick={() => openExternalUrl(legalDocUrl("terms", i18n.currentLocale))}
      >
        {i18n.t("welcome.termsOfService")}
      </LinkButton>
      {i18n.t("welcome.and")}
      <LinkButton
        tone="muted"
        onclick={() => openExternalUrl(legalDocUrl("privacy", i18n.currentLocale))}
      >
        {i18n.t("welcome.privacyPolicy")}
      </LinkButton>.
    </p>
  </div>
</div>
