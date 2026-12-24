<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import type { SyncSetupSummary } from "../../stores/onedrive.svelte";
  import OneDriveSyncWalkthroughModal from "./OneDriveSyncWalkthroughModal.svelte";

  const noop = () => {};

  const sampleSummary: SyncSetupSummary = {
    hasOtherDeviceData: true,
    playlistsCount: 14,
    stationsCount: 6,
    pinsCount: 4,
    suggestedFolders: [
      {
        sourceKey: "local:desktop-music",
        path: "D:\\Music",
        originDeviceName: "Desktop PC",
        nickname: "Main Library",
        icon: null,
        color: null,
      },
    ],
    serversNeedingPassword: [
      {
        id: 1,
        kind: "subsonic",
        name: "Home Navidrome",
        url: "https://music.example.com",
        username: "eric",
      },
    ],
    waitingSongsCount: 248,
    walkthroughDismissed: false,
  };

  const { Story } = defineMeta({
    title: "Overlays/OneDriveSyncWalkthroughModal",
    component: OneDriveSyncWalkthroughModal,
    render: template,
    args: {
      onClose: noop,
      summaryOverride: sampleSummary,
      initialStep: 0,
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof OneDriveSyncWalkthroughModal>)}
  <OneDriveSyncWalkthroughModal {...args} />
{/snippet}

<Story name="Step 1 - Found on OneDrive" />

<Story
  name="Step 2 - Match folders and passwords"
  args={{
    initialStep: 1,
  }}
/>

<Story
  name="Step 3 - Matching progress"
  args={{
    initialStep: 2,
  }}
/>
