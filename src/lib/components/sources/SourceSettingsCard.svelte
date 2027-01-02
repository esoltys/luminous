<!--
  @component
  Shows the matching Settings → Sources card (badge, address, status, and quick actions) for a
  source open at its root in the Files view. Keyed by `sourceKey(source)` at the call site so
  switching sources resets any open edit dialog and re-checks only that source's connection.
-->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { collectionStore } from "../../stores/collection.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { onedriveMusicStore } from "../../stores/onedriveMusic.svelte";
  import type { FileSource } from "../../types";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import FolderRow from "./FolderRow.svelte";
  import OneDriveFolderRow from "./OneDriveFolderRow.svelte";
  import RemoteServerDialog from "./RemoteServerDialog.svelte";
  import RemoteServerRow from "./RemoteServerRow.svelte";
  import { RemoteSourceList } from "./remoteSources.svelte";

  let { source }: { source: FileSource } = $props();

  const remoteKind = untrack(() =>
    source.kind === "webdav" || source.kind === "subsonic" ? source.kind : null,
  );
  const remoteList = remoteKind ? new RemoteSourceList(remoteKind) : null;

  const folder = $derived(
    source.kind === "folder" ? collectionStore.directories.find((d) => d.id === source.id) : null,
  );
  const onedriveFolder = $derived(
    source.kind === "onedrive" ? onedriveMusicStore.folders.find((f) => f.id === source.id) : null,
  );
  const remoteServer = $derived(
    remoteList ? remoteList.servers.find((s) => s.id === source.id) : null,
  );

  onMount(() => {
    if (source.kind === "onedrive" && onedriveMusicStore.folders.length === 0) {
      void onedriveMusicStore.init();
    }
    if (remoteList && remoteServer) {
      remoteList.checkConnection(remoteServer);
    }
  });
</script>

{#if folder}
  <FolderRow directory={folder} />
{:else if onedriveFolder}
  <OneDriveFolderRow folder={onedriveFolder} />
  {#if onedriveMusicStore.error}
    <InlineMessage role="alert">
      <ErrorWithDetails failed={i18n.t("onedrive.musicFailed")} error={onedriveMusicStore.error} />
    </InlineMessage>
  {/if}
{:else if remoteList && remoteServer}
  <RemoteServerRow list={remoteList} server={remoteServer} />
  <RemoteServerDialog list={remoteList} />
{/if}
