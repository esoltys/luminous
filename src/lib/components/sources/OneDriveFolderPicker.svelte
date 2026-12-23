<!--
  @component
  The dialog for choosing a OneDrive folder as a music source: a breadcrumb over the user's own
  drive and the folders at the current level. Opening it asks Microsoft for read access to the
  user's files (once; a granted permission isn't asked again), so the permission is requested at
  the moment the user sets the source up. Choosing a folder adds it and starts a scan.
-->
<script lang="ts">
  import {
    CaretRightIcon as CaretRight,
    CircleNotchIcon as LoaderCircle,
    FolderIcon as Folder,
  } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import { onedriveMusicStore, type OneDriveBrowseFolder } from "../../stores/onedriveMusic.svelte";
  import Button from "../Button.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Modal from "../Modal.svelte";

  let { onClose }: { onClose: () => void } = $props();

  /** The folders opened so far; empty is the top level of the drive. */
  let trail = $state<OneDriveBrowseFolder[]>([]);
  let folders = $state<OneDriveBrowseFolder[]>([]);
  let loading = $state(true);
  let adding = $state(false);
  let error = $state<string | null>(null);

  const current = $derived(trail.at(-1) ?? null);
  const currentPath = $derived(`/${trail.map((f) => f.name).join("/")}`);

  async function open(level: OneDriveBrowseFolder[]) {
    loading = true;
    error = null;
    try {
      const next = await onedriveMusicStore.browse(level.at(-1)?.id ?? null);
      trail = level;
      folders = next;
    } catch (e) {
      error = typeof e === "string" ? e : String(e);
    } finally {
      loading = false;
    }
  }

  async function start() {
    loading = true;
    error = null;
    await onedriveStore.init();
    try {
      await onedriveMusicStore.ensureAccess();
    } catch (e) {
      error = typeof e === "string" ? e : String(e);
      loading = false;
      return;
    }
    await open([]);
  }

  async function reconnect() {
    error = null;
    loading = true;
    await onedriveStore.signIn();
    if (onedriveStore.signedIn && !onedriveStore.error) {
      await start();
    } else {
      error = onedriveStore.error ?? error;
      loading = false;
    }
  }

  async function choose() {
    if (!current || adding) return;
    adding = true;
    const added = await onedriveMusicStore.add(current, currentPath);
    adding = false;
    if (added) onClose();
    else error = onedriveMusicStore.error;
  }

  $effect(() => {
    void start();
  });
</script>

<Modal {onClose} title={i18n.t("settingsCards.onedrivePickerTitle")} size="md">
  <div class="p-6 flex flex-col gap-3 min-h-0">
    <nav
      class="flex flex-wrap items-center gap-1 text-xs text-brand-text-secondary"
      aria-label={i18n.t("settingsCards.onedrivePickerTitle")}
    >
      <LinkButton inline onclick={() => open([])} disabled={loading}>
        {i18n.t("settingsCards.onedrivePickerRoot")}
      </LinkButton>
      {#each trail as folder, index (folder.id)}
        <CaretRight class="w-3 h-3 rtl:rotate-180" />
        <LinkButton inline onclick={() => open(trail.slice(0, index + 1))} disabled={loading}>
          <span dir="auto">{folder.name}</span>
        </LinkButton>
      {/each}
    </nav>

    {#if error}
      <div class="flex items-start justify-between gap-3">
        <InlineMessage role="alert">
          <ErrorWithDetails failed={i18n.t("onedrive.browseFailed")} {error} />
        </InlineMessage>
        <Button
          onclick={reconnect}
          variant="secondary"
          size="sm"
          disabled={loading}
          class="shrink-0"
        >
          {i18n.t("onedrive.signIn", {}, "Sign in")}
        </Button>
      </div>
    {/if}

    <div class="flex-1 min-h-0 overflow-y-auto space-y-1 max-h-72">
      {#if loading}
        <div class="flex flex-col items-center gap-2 py-6">
          <LoaderCircle class="w-5 h-5 animate-spin text-brand-accent-text" />
          {#if onedriveStore.awaitingBrowserAuth}
            <p class="text-xs text-brand-text-secondary text-center">
              {i18n.t("auth.waitingForBrowser", {}, "Waiting for authorization in browser…")}
            </p>
          {/if}
        </div>
      {:else if folders.length === 0 && !error}
        <p class="text-xs text-brand-text-secondary text-center py-6">
          {i18n.t("settingsCards.onedrivePickerEmpty")}
        </p>
      {:else}
        {#each folders as folder (folder.id)}
          <button
            type="button"
            class="w-full flex items-center gap-2 px-3 py-2 rounded-lg text-start text-xs text-brand-text-primary hover:bg-brand-main transition-colors"
            onclick={() => open([...trail, folder])}
          >
            <Folder class="w-4 h-4 shrink-0 text-brand-accent-text" />
            <span class="truncate" dir="auto">{folder.name}</span>
          </button>
        {/each}
      {/if}
    </div>

    <div class="flex justify-end">
      <Button onclick={choose} disabled={!current || loading || adding} variant="primary" size="md">
        {i18n.t("settingsCards.onedrivePickerSelect")}
      </Button>
    </div>
  </div>
</Modal>
