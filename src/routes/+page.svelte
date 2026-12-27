<script lang="ts">
  import { smartBuilderStore } from "../lib/stores/smartBuilder.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { themeStore } from "../lib/stores/theme.svelte";
  import { addonsStore } from "../lib/stores/addons.svelte";
  import { syncAddonVisualizers } from "../lib/visualizers/addonVisualizers";
  import { announceUpgrade } from "../lib/utils/announceUpgrade";
  import { collectionStore } from "../lib/stores/collection.svelte";
  import {
    navigationStore,
    type ActiveTab,
    type ActiveSubTab,
  } from "../lib/stores/navigation.svelte";
  import { playerStore } from "../lib/stores/player.svelte";
  import { playlistsStore } from "../lib/stores/playlists.svelte";
  import { shouldSkipGlobalShortcut, visualizerStepForKey } from "../lib/utils/globalShortcuts";
  import { visualizerStore } from "../lib/stores/visualizer.svelte";

  let isInitialized = $state(false);

  const SEEK_STEP_NS = 10_000_000_000;
  const VOLUME_STEP = 0.05;

  function handleKeyboardShortcut(event: KeyboardEvent) {
    if (shouldSkipGlobalShortcut(event)) return;

    const visualizerStep = visualizerStepForKey(event);
    if (visualizerStep !== 0) {
      if (!visualizerStore.canSwitch) return;
      event.preventDefault();
      visualizerStore.cycle(visualizerStep);
      return;
    }

    switch (event.code) {
      case "Space":
        event.preventDefault();
        playerStore
          .togglePlayPause()
          .catch((err) => console.error("Failed to toggle playback:", err));
        break;
      case "ArrowLeft":
        event.preventDefault();
        playerStore.previous().catch((err) => console.error("Failed to play previous track:", err));
        break;
      case "ArrowRight":
        event.preventDefault();
        playerStore.next().catch((err) => console.error("Failed to play next track:", err));
        break;
      case "ArrowUp":
        event.preventDefault();
        playerStore
          .adjustVolume(VOLUME_STEP)
          .catch((err) => console.error("Failed to increase volume:", err));
        break;
      case "ArrowDown":
        event.preventDefault();
        playerStore
          .adjustVolume(-VOLUME_STEP)
          .catch((err) => console.error("Failed to decrease volume:", err));
        break;
      case "PageUp":
        event.preventDefault();
        playerStore
          .seekRelative(-SEEK_STEP_NS)
          .catch((err) => console.error("Failed to seek backward:", err));
        break;
      case "PageDown":
        event.preventDefault();
        playerStore
          .seekRelative(SEEK_STEP_NS)
          .catch((err) => console.error("Failed to seek forward:", err));
        break;
    }
  }

  onMount(() => {
    window.addEventListener("keydown", handleKeyboardShortcut);

    (async () => {
      // Initialize theme store first to prevent flash of default theme
      syncAddonVisualizers();
      await addonsStore.init();
      await themeStore.init();
      // The backend answers with `addon-state-changed` events; asking only after the
      // listeners are attached means none can be missed, even after a webview reload.
      invoke("refresh_addons").catch((err) => console.error("Failed to refresh add-ons:", err));

      try {
        const settings = await invoke<Record<string, string>>("get_all_app_settings");
        if (settings) {
          if (settings.active_tab) {
            if (settings.active_tab === "equalizer") {
              navigationStore.activeTab = "settings";
              invoke("set_app_setting", { key: "active_tab", value: "settings" }).catch((err) => {
                console.error("Failed to save migrated active_tab:", err);
              });
              invoke("set_app_setting", { key: "active_settings_tab", value: "equalizer" }).catch(
                (err) => {
                  console.error("Failed to save migrated active_settings_tab:", err);
                },
              );
            } else {
              navigationStore.activeTab = settings.active_tab as ActiveTab;
            }
          }
          navigationStore.restoreSettingsSubTab(settings.active_settings_tab);
          if (settings.active_sub_tab) {
            navigationStore.activeSubTab = settings.active_sub_tab as ActiveSubTab;
          }
        }
      } catch (e) {
        console.error("Failed to restore app settings:", e);
      } finally {
        isInitialized = true;
        // After the restore, so the modal opens over the state the user left.
        void announceUpgrade();
      }
    })();

    return () => {
      window.removeEventListener("keydown", handleKeyboardShortcut);
    };
  });

  $effect(() => {
    if (isInitialized) {
      invoke("set_app_setting", { key: "active_tab", value: navigationStore.activeTab }).catch(
        (err) => {
          console.error("Failed to save active_tab:", err);
        },
      );
    }
  });

  $effect(() => {
    if (isInitialized) {
      invoke("set_app_setting", {
        key: "active_sub_tab",
        value: navigationStore.activeSubTab,
      }).catch((err) => {
        console.error("Failed to save active_sub_tab:", err);
      });
    }
  });

  $effect(() => {
    // Reconcile navigation state when collection or playlists data changes
    // to drop stale targets restored from previous sessions.
    const _statsLoaded = collectionStore.statsLoaded;
    const _isScanning = collectionStore.isScanning;
    const _albums = collectionStore.albums;
    const _artists = collectionStore.artists;
    const _playlists = playlistsStore.playlists;
    navigationStore.reconcile();
  });
  import SmartPlaylistBuilderModal from "../lib/components/SmartPlaylistBuilderModal.svelte";
</script>

<div class="flex flex-col h-full overflow-hidden bg-brand-main font-sans">
  <!-- Main View Content Area -->
  <div class="flex-1 min-w-0 overflow-hidden flex flex-col">
    {#if navigationStore.activeTab === "home"}
      {#await import("../lib/components/HomeView.svelte") then { default: HomeView }}
        <HomeView />
      {/await}
    {:else if navigationStore.activeTab === "collection"}
      {#await import("../lib/components/CollectionView.svelte") then { default: CollectionView }}
        <CollectionView />
      {/await}
    {:else if navigationStore.activeTab === "playlists"}
      {#await import("../lib/components/PlaylistsCollectionView.svelte") then { default: PlaylistsCollectionView }}
        <PlaylistsCollectionView />
      {/await}
    {:else if navigationStore.activeTab === "files"}
      {#await import("../lib/components/files/FilesView.svelte") then { default: FilesView }}
        <FilesView />
      {/await}
    {:else if navigationStore.activeTab === "radio"}
      {#await import("../lib/components/radio/RadioView.svelte") then { default: RadioView }}
        <RadioView />
      {/await}
    {:else if navigationStore.activeTab === "settings"}
      {#await import("../lib/components/SettingsView.svelte") then { default: SettingsView }}
        <SettingsView />
      {/await}
    {:else if navigationStore.activeTab === "lyrics"}
      {#await import("../lib/components/LyricsView.svelte") then { default: LyricsView }}
        <LyricsView />
      {/await}
    {:else if navigationStore.activeTab === "stats"}
      {#await import("../lib/components/StatsView.svelte") then { default: StatsView }}
        <StatsView />
      {/await}
    {:else if navigationStore.activeTab === "organize"}
      {#await import("../lib/components/OrganizeView.svelte") then { default: OrganizeView }}
        <OrganizeView />
      {/await}
    {:else if navigationStore.activeTab === "help"}
      {#await import("../lib/components/HelpView.svelte") then { default: HelpView }}
        <HelpView />
      {/await}
    {:else if navigationStore.activeTab === "support"}
      {#await import("../lib/components/SupportView.svelte") then { default: SupportView }}
        <SupportView />
      {/await}
    {/if}
  </div>
</div>

{#if smartBuilderStore.isOpen}
  <SmartPlaylistBuilderModal
    initialRules={smartBuilderStore.rules}
    editing={smartBuilderStore.editing}
    onClose={() => smartBuilderStore.close()}
  />
{/if}
