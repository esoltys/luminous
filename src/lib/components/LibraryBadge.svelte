<!--
  @component
  Music folder badge showing the directory's custom icon, colour, and nickname/path,
  or a muted warning state when `directory.is_available` is `false`.
-->
<script lang="ts">
  import { displayPath } from "../stores/displayPath.svelte";
  import type { Component } from "svelte";
  import type { BadgeSource } from "../types";
  import { getDirectoryDisplayName } from "../utils/pathUtils";
  import StatusPill, { type StatusPillSize } from "./StatusPill.svelte";
  import {
    FolderIcon,
    HardDriveIcon,
    CloudIcon,
    DesktopIcon,
    UsbIcon,
    HouseIcon,
    DiscIcon,
    MusicNotesIcon,
    ArchiveIcon,
    BroadcastIcon,
    WarningIcon,
  } from "phosphor-svelte";

  interface Props {
    directory: BadgeSource;
    size?: StatusPillSize;
    /** Renders icon-only when `false`. */
    showName?: boolean;
    class?: string;
  }

  let { directory, size = "sm", showName = true, class: className = "" }: Props = $props();

  const ICONS: Record<string, Component<any>> = {
    folder: FolderIcon,
    "hard-drive": HardDriveIcon,
    cloud: CloudIcon,
    desktop: DesktopIcon,
    usb: UsbIcon,
    house: HouseIcon,
    disc: DiscIcon,
    music: MusicNotesIcon,
    archive: ArchiveIcon,
    broadcast: BroadcastIcon,
  };

  let IconComponent = $derived(
    directory.icon && ICONS[directory.icon] ? ICONS[directory.icon] : FolderIcon,
  );

  let displayName = $derived(getDirectoryDisplayName(directory));
  let isUnavailable = $derived(directory.is_available === false);
</script>

<StatusPill
  label={showName ? displayName : undefined}
  {size}
  muted={isUnavailable}
  borderColor={directory.color}
  title={isUnavailable
    ? `${displayName} (Disconnected) — ${displayPath(directory.path)}`
    : `${displayName} — ${displayPath(directory.path)}`}
  class={className}
>
  {#snippet icon(iconClass)}
    {#if isUnavailable}
      <WarningIcon
        class="{size === 'xs' ? 'w-2.5 h-2.5' : 'w-3.5 h-3.5'} text-brand-text-primary shrink-0"
      />
    {:else}
      <IconComponent class={iconClass} />
    {/if}
  {/snippet}
</StatusPill>
