<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import Input from "./Input.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { withFailureToast } from "../utils/actionError";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";

  interface Props {
    songIds: number[];
    defaultName: string;
    onClose: () => void;
    inputId?: string;
  }

  let {
    songIds,
    defaultName,
    onClose,
    inputId = "save-custom-playlist-name-input",
  }: Props = $props();

  const CustomPlaylistIcon = getPlaylistCardTheme("manual").icon;

  let playlistName = $state(untrack(() => defaultName));
  let isSaving = $state(false);

  async function confirmSave() {
    const trimmed = playlistName.trim();
    if (!trimmed || songIds.length === 0 || isSaving) return;
    isSaving = true;
    await withFailureToast("createPlaylist", trimmed, async () => {
      const created = await playlistsStore.createPlaylist(trimmed);
      await playlistsStore.addSongsToPlaylist(created.id, songIds);
      playlistsStore.selectPlaylist(created.id);
      navigationStore.viewPlaylist(created.id);
      onClose();
    });
    isSaving = false;
  }
</script>

<Modal
  title={i18n.t("playlists.saveQueueAsPlaylist", {}, "Save as custom playlist")}
  {onClose}
  size="sm"
>
  {#snippet icon()}
    <CustomPlaylistIcon class="w-4 h-4 text-brand-accent-text" />
  {/snippet}

  <form
    onsubmit={(e) => {
      e.preventDefault();
      confirmSave();
    }}
    class="flex flex-col gap-4 p-6 bg-brand-sidebar"
  >
    <div class="flex flex-col gap-1.5">
      <label for={inputId} class="label-field text-brand-text-secondary">
        {i18n.t("playlists.saveQueueNameLabel")}
      </label>
      <Input
        id={inputId}
        type="text"
        bind:value={playlistName}
        placeholder={i18n.t("playlists.saveQueueNamePlaceholder")}
        class="w-full"
        required
        autofocus
      />
    </div>

    <div class="flex items-center justify-end gap-3 pt-2">
      <Button onclick={onClose} variant="secondary" size="sm">
        {i18n.t("playlists.cancel", {}, "Cancel")}
      </Button>
      <Button type="submit" variant="primary" size="sm" disabled={isSaving}>
        {i18n.t("common.save")}
      </Button>
    </div>
  </form>
</Modal>
