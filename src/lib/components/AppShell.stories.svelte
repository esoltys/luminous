<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import AppShell from "./AppShell.svelte";
  import HomeView from "./HomeView.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { sampleLibraryIpc, sampleSong } from "../testing/storyData";

  /**
   * Configures shell stores for a full-window story and restores the previous
   * values when leaving the story, so stories never leak state into each other.
   */
  function setupShell(options: { miniplayer?: boolean } = {}) {
    const prevPlayer = {
      currentSong: playerStore.currentSong,
      state: playerStore.state,
      positionNanosec: playerStore.positionNanosec,
      volume: playerStore.volume,
      shuffleMode: playerStore.shuffleMode,
      repeatMode: playerStore.repeatMode,
    };
    const prevLayout = {
      sidebarOpen: windowLayoutStore.sidebarOpen,
      rightPanelPinned: windowLayoutStore.rightPanelPinned,
      rightPanelPeeking: windowLayoutStore.rightPanelPeeking,
      immersiveMode: windowLayoutStore.immersiveMode,
      isMiniplayer: windowLayoutStore.isMiniplayer,
    };
    const prevActiveTab = navigationStore.activeTab;

    playerStore.currentSong = sampleSong;
    playerStore.state = "playing";
    playerStore.positionNanosec = 58_000_000_000;
    playerStore.volume = 0.8;
    playerStore.shuffleMode = "off";
    playerStore.repeatMode = "off";

    windowLayoutStore.sidebarOpen = true;
    windowLayoutStore.rightPanelPinned = true;
    windowLayoutStore.rightPanelPeeking = false;
    windowLayoutStore.immersiveMode = false;
    windowLayoutStore.isMiniplayer = options.miniplayer ?? false;

    navigationStore.activeTab = "home";

    return () => {
      Object.assign(playerStore, prevPlayer);
      Object.assign(windowLayoutStore, prevLayout);
      navigationStore.activeTab = prevActiveTab;
    };
  }

  const { Story } = defineMeta({
    title: "Navigation/AppShell",
    component: AppShell,
    render: template,
    parameters: {
      layout: "fullscreen",
      ipc: sampleLibraryIpc,
      docs: { story: { inline: false, height: "760px" } },
    },
  });
</script>

{#snippet template()}
  <AppShell>
    <HomeView />
  </AppShell>
{/snippet}

<!-- Full desktop window (>= 1100px): expanded sidebar, right panel, and PlayerBar with live spectrum. -->
<Story
  name="Wide"
  beforeEach={() => setupShell()}
  globals={{ viewport: { value: "wide", isRotated: false } }}
/>

<!-- Expanded sidebar (1024-1099px): right panel visible, PlayerBar drops live spectrum. -->
<Story
  name="Expanded"
  beforeEach={() => setupShell()}
  globals={{ viewport: { value: "expanded", isRotated: false } }}
/>

<!-- Medium window (768-1023px): sidebar auto-collapses to its 64px icon rail, right panel stays visible. -->
<Story
  name="Medium"
  beforeEach={() => setupShell()}
  globals={{ viewport: { value: "medium", isRotated: false } }}
/>

<!-- Compact window (640-767px): collapsed sidebar, right panel auto-hides, PlayerBar drops shuffle/repeat. -->
<Story
  name="Compact"
  beforeEach={() => setupShell()}
  globals={{ viewport: { value: "compact", isRotated: false } }}
/>

<!-- Narrow window (< 640px): forced Immersive Mode with compact PlayerBar. -->
<Story
  name="Narrow"
  beforeEach={() => setupShell()}
  globals={{ viewport: { value: "narrow", isRotated: false } }}
/>

<!-- Short window (< 160px tall): playbar-only mode fills the window edge-to-edge. -->
<Story
  name="Short (playbar only)"
  beforeEach={() => setupShell()}
  globals={{ viewport: { value: "short", isRotated: false } }}
/>

<!-- Miniplayer mode: compact floating player window (300x360). -->
<Story
  name="Miniplayer"
  beforeEach={() => setupShell({ miniplayer: true })}
  globals={{ viewport: { value: "miniplayer", isRotated: false } }}
/>
