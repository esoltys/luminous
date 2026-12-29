<!--
  @component
  Renders the add/edit dialog (`WebDavModal` or `SubsonicModal`) for a `RemoteSourceList` while
  `list.dialog` is open.
-->
<script lang="ts">
  import type { SubsonicServer, WebDavServer } from "../../types";
  import SubsonicModal from "../SubsonicModal.svelte";
  import WebDavModal from "../WebDavModal.svelte";
  import type { RemoteSourceList } from "./remoteSources.svelte";

  let { list }: { list: RemoteSourceList } = $props();

  function saved() {
    list.closeDialog();
    list.load();
  }
</script>

{#if list.dialog}
  {#if list.kind === "webdav"}
    <WebDavModal
      server={list.dialog.server as WebDavServer | null}
      onClose={() => list.closeDialog()}
      onSaved={saved}
    />
  {:else}
    <SubsonicModal
      server={list.dialog.server as SubsonicServer | null}
      onClose={() => list.closeDialog()}
      onSaved={saved}
    />
  {/if}
{/if}
