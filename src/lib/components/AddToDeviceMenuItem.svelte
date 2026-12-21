<script lang="ts">
  import { DeviceMobileSpeakerIcon } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { filesStore } from "../stores/files.svelte";
  import { devicesStore } from "../stores/devices.svelte";
  import { deviceName, syncStorage } from "../utils/devices";
  import { formatStorageSize } from "../utils/formatters";
  import type { SyncSource, ConnectedDevice } from "../types";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuSubmenu from "./ContextMenuSubmenu.svelte";

  interface Props {
    source?: SyncSource;
    sourceName?: string;
    songIds?: number[];
    onClose: () => void;
  }

  let { source, sourceName, songIds, onClose }: Props = $props();

  const devices = $derived(filesStore.devices);

  $effect(() => {
    for (const dev of devices) {
      if (!devicesStore.syncStates[dev.id]) {
        devicesStore.refreshSyncState(dev.id);
      }
    }
  });

  function isDeviceInSync(dev: ConnectedDevice): boolean {
    if (songIds && songIds.length > 0) {
      return devicesStore.areSongsInSync(dev.id, songIds);
    }
    if (source) {
      return devicesStore.isSourceInSync(dev.id, source);
    }
    return false;
  }

  const allInSync = $derived(devices.length > 0 && devices.every((d) => isDeviceInSync(d)));

  async function handleToggleDevice(device: ConnectedDevice, closeSubmenu?: () => void) {
    closeSubmenu?.();
    await devicesStore.toggleDeviceSync(device, source, sourceName, songIds);
    onClose();
  }
</script>

{#if devices.length === 1}
  {const dev = $derived(devices[0])}
  {const inSync = $derived(isDeviceInSync(dev))}
  <ContextMenuItem
    icon={DeviceMobileSpeakerIcon}
    label={inSync
      ? i18n.t("devices.removeFromDeviceName", { device: deviceName(dev) })
      : i18n.t("devices.addToDevice", { device: deviceName(dev) })}
    onclick={() => handleToggleDevice(dev)}
  />
{:else if devices.length > 1}
  <ContextMenuSubmenu
    icon={DeviceMobileSpeakerIcon}
    label={allInSync
      ? i18n.t("devices.removeFromPortablePlayer")
      : i18n.t("devices.addToPortablePlayer")}
    width={224}
  >
    {#snippet children(close)}
      {#each devices as dev (dev.id)}
        {const name = $derived(deviceName(dev))}
        {const storage = $derived(syncStorage(dev, devicesStore.syncStates[dev.id]?.settings))}
        {const inSync = $derived(isDeviceInSync(dev))}
        <ContextMenuItem
          icon={DeviceMobileSpeakerIcon}
          label={name}
          title={name}
          truncate
          checked={inSync}
          onclick={() => handleToggleDevice(dev, close)}
        >
          {#snippet trailing()}
            {#if inSync}
              <span class="text-[10px] text-brand-text-secondary">{i18n.t("devices.inSync")}</span>
            {:else if storage}
              <span class="text-[10px] text-brand-text-secondary">
                {formatStorageSize(storage.freeBytes)}
              </span>
            {/if}
          {/snippet}
        </ContextMenuItem>
      {/each}
    {/snippet}
  </ContextMenuSubmenu>
{/if}
