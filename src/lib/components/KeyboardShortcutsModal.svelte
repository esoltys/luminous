<script lang="ts">
  import { KeyboardIcon as Keyboard } from "phosphor-svelte";
  import Modal from "./Modal.svelte";
  import { i18n } from "../stores/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  type ShortcutEntry = { keys: string[]; label: string };
  type ShortcutGroup = { title: string; entries: ShortcutEntry[] };

  let groups = $derived<ShortcutGroup[]>([
    {
      title: i18n.t("shortcuts.groupPlayback"),
      entries: [
        { keys: ["Space"], label: i18n.t("shortcuts.playPause") },
        { keys: ["←"], label: i18n.t("shortcuts.previousTrack") },
        { keys: ["→"], label: i18n.t("shortcuts.nextTrack") },
        { keys: ["↑"], label: i18n.t("shortcuts.volumeUp") },
        { keys: ["↓"], label: i18n.t("shortcuts.volumeDown") },
        { keys: ["Page Up"], label: i18n.t("shortcuts.seekBack") },
        { keys: ["Page Down"], label: i18n.t("shortcuts.seekForward") },
        { keys: ["Ctrl", "D"], label: i18n.t("shortcuts.toggleFavourite") },
      ],
    },
    {
      title: i18n.t("shortcuts.groupNavigation"),
      entries: [
        { keys: ["Ctrl", "L"], label: i18n.t("shortcuts.focusSearch") },
        { keys: ["Ctrl", "F"], label: i18n.t("shortcuts.focusSearch") },
        { keys: ["/"], label: i18n.t("shortcuts.focusSearch") },
        { keys: ["Esc"], label: i18n.t("shortcuts.closeSearch") },
        { keys: ["Ctrl", "O"], label: i18n.t("shortcuts.openSong") },
        { keys: ["Ctrl", "["], label: i18n.t("shortcuts.goBack") },
        { keys: ["Ctrl", "]"], label: i18n.t("shortcuts.goForward") },
      ],
    },
    {
      title: i18n.t("shortcuts.groupLayout"),
      entries: [
        { keys: ["Ctrl", "1"], label: i18n.t("shortcuts.toggleSidebar") },
        { keys: ["Ctrl", "2"], label: i18n.t("shortcuts.toggleImmersive") },
        { keys: ["Ctrl", "4"], label: i18n.t("shortcuts.toggleImmersiveVisualizer") },
        { keys: ["Ctrl", "I"], label: i18n.t("shortcuts.toggleRightPanel") },
        { keys: ["Ctrl", "Shift", "M"], label: i18n.t("shortcuts.toggleMiniplayer") },
        { keys: ["Ctrl", "Shift", "F"], label: i18n.t("shortcuts.toggleFullscreen") },
        { keys: ["F11"], label: i18n.t("shortcuts.toggleFullscreen") },
        { keys: ["Esc"], label: i18n.t("shortcuts.exitFullscreenOrImmersive") },
        { keys: ["["], label: i18n.t("shortcuts.previousVisualizer") },
        { keys: ["]"], label: i18n.t("shortcuts.nextVisualizer") },
        { keys: ["Ctrl", "Shift", "L"], label: i18n.t("shortcuts.openLyrics") },
        { keys: ["Ctrl", "Shift", "E"], label: i18n.t("shortcuts.openEqualizer") },
        { keys: ["Ctrl", ","], label: i18n.t("shortcuts.openSettings") },
        { keys: ["Ctrl", "/"], label: i18n.t("shortcuts.showShortcuts") },
      ],
    },
  ]);
</script>

<Modal {onClose} closeOnBackdropClick title={i18n.t("shortcuts.title")} class="max-h-[85vh]">
  {#snippet icon()}
    <Keyboard class="w-4 h-4 text-brand-accent-text" />
  {/snippet}

  <div class="flex-1 overflow-y-auto p-6 flex flex-col gap-6">
    {#each groups as group (group.title)}
      <div>
        <h3 class="label-heading text-brand-text-secondary mb-2">
          {group.title}
        </h3>
        <div
          class="rounded-xl border border-brand-border/60 divide-y divide-brand-border/40 overflow-hidden"
        >
          {#each group.entries as entry (entry.keys.join("+"))}
            <div class="flex items-center justify-between gap-4 px-4 py-2.5 bg-brand-main/30">
              <div class="flex items-center gap-1.5 shrink-0">
                {#each entry.keys as key (key)}
                  <kbd
                    class="min-w-[1.75rem] px-2 py-1 rounded-lg bg-brand-main border border-brand-border text-xs font-semibold text-brand-text-primary text-center"
                  >
                    {key}
                  </kbd>
                {/each}
              </div>
              <span class="text-sm text-brand-text-secondary text-end">{entry.label}</span>
            </div>
          {/each}
        </div>
      </div>
    {/each}

    <p class="text-xs text-brand-text-secondary text-center">{i18n.t("shortcuts.footnote")}</p>
  </div>
</Modal>
