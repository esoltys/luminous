<!--
  @component
  Top-level application shell framing the sidebar, top navigation, main route content,
  collapsible right panel, bottom player dock (or miniplayer/immersive modes), and global
  overlays (tag editor, welcome/walkthrough, update modal, keyboard shortcuts, and toasts).
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import TopNavigation from "./TopNavigation.svelte";
  import Sidebar from "./Sidebar.svelte";
  import RightPanelHost from "./RightPanelHost.svelte";
  import PlayerBar from "./PlayerBar.svelte";
  import AddonOverlay from "./AddonOverlay.svelte";
  import AreaPatternLayer from "./AreaPatternLayer.svelte";
  import { slide, fly, fade, prefersReducedMotion } from "../utils/motion";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { openerStore } from "../stores/opener.svelte";
  import { immersiveDock } from "../stores/immersiveDock.svelte";
  import { playerStore } from "../stores/player.svelte";
  import StationListImportDialog from "./radio/StationListImportDialog.svelte";
  import CoverDropConfirmModal from "./CoverDropConfirmModal.svelte";
  import { retrieveArtistImageTask } from "../utils/artistDetails";
  import ImmersiveCover from "./ImmersiveCover.svelte";
  import Miniplayer from "./Miniplayer.svelte";
  import ImmersiveSessionWrap from "./ImmersiveSessionWrap.svelte";
  import ImmersiveVisualizer from "./ImmersiveVisualizer.svelte";
  import SongProgressStrip from "./SongProgressStrip.svelte";
  import KeyboardShortcutsModal from "./KeyboardShortcutsModal.svelte";
  import Toast from "./Toast.svelte";
  import ReadOnlyLibraryBanner from "./ReadOnlyLibraryBanner.svelte";
  import SongDragGhost from "./SongDragGhost.svelte";
  import WalkthroughOverlay from "./WalkthroughOverlay.svelte";
  import WelcomeScreen from "./WelcomeScreen.svelte";
  import UpdateModal from "./UpdateModal.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import IconDefaults from "./IconDefaults.svelte";
  import { MusicNotesIcon as Music, CloudArrowUpIcon as UploadCloud } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { walkthroughStore } from "../stores/walkthrough.svelte";
  import { welcomeStore } from "../stores/welcome.svelte";
  import { updateModalStore } from "../stores/updateModal.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { generateEllipseGradientSvg } from "../utils/ellipseGradient";
  import { inlineArrowResizeStep, inlineResizeDelta } from "../utils/rtl";
  import TagEditor from "./TagEditor.svelte";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import AddStationModal from "./radio/AddStationModal.svelte";
  import { radioStore } from "../stores/radio.svelte";
  import DeviceSyncDrawer from "./devices/DeviceSyncDrawer.svelte";
  import FileFailuresModal from "./FileFailuresModal.svelte";
  import {
    SIDEBAR_MIN_WIDTH_PX,
    SIDEBAR_MAX_WIDTH_PX,
    SIDEBAR_COLLAPSED_WIDTH_PX,
    PANEL_RESIZE_STEP_PX,
    PLAYER_DOCK_CONTENT_RESERVE_PX,
    doesPlayerDockCoverLeft,
  } from "../constants";

  interface Props {
    /** Main route content rendered inside `<main>`. */
    children: Snippet;
    /** Controls the keyboard shortcuts modal. */
    shortcutsModalOpen?: boolean;
  }

  let { children, shortcutsModalOpen = $bindable(false) }: Props = $props();

  const PANEL_SLIDE_MS = 250;

  let isResizingSidebar = $state(false);
  let instantLayout = $state(false);

  /**
   * Applies a layout state change without CSS transitions, keeping
   * `.instant-layout` active for two frames so the first style recalc sees it.
   */
  export function instantly(change: () => void) {
    instantLayout = true;
    change();
    requestAnimationFrame(() => requestAnimationFrame(() => (instantLayout = false)));
  }

  // Visual-only override: never touches the stored sidebarWidth preference,
  // so widening the window back out restores exactly the width the user had.
  // Declared before `dockCoversSidebar`, which reads it.
  let effectiveSidebarWidth = $derived(
    windowLayoutStore.isSidebarAutoCollapsed
      ? SIDEBAR_COLLAPSED_WIDTH_PX
      : windowLayoutStore.sidebarWidth,
  );

  // The floating PlayerBar dock renders only with a song. The same
  // condition drives the `pb-dock` bottom padding (app.css) every view uses to clear it.
  const dockVisible = $derived(!!playerStore.currentSong);
  const dockCoversSidebar = $derived(
    dockVisible && doesPlayerDockCoverLeft(windowLayoutStore.viewportWidth, effectiveSidebarWidth),
  );

  // Immersive ambient background: a layered-ellipse SVG gradient tinted from
  // the current song's extracted artwork colors, seeded by song id so it's
  // stable while a track plays and only regenerates on track change. This
  // replaced a `blur-3xl` full-window CoverArt layer that was skipped on
  // Linux entirely (see #452) — WebKitGTK's compositor choked on a
  // continuous CSS blur() over a scaled image. Pure SVG with no blur/
  // backdrop-filter renders identically (and cheaply) on every platform, so
  // the immersive view no longer needs a Linux-specific fallback here.
  let immersiveAmbientSvg = $derived.by(() => {
    const art = themeStore.artworkColors;
    const colors = art
      ? [art.vibrant, art.darkVibrant, art.lightVibrant, art.muted].filter((c): c is string => !!c)
      : undefined;
    return generateEllipseGradientSvg({
      colors,
      seed:
        playerStore.currentSong?.id ??
        playerStore.completedSession?.completedAt ??
        "immersive-empty",
    });
  });

  // There's no way to exit immersive mode when nothing is playing — the only
  // toggle lives on the PlayerBar, which is itself hidden whenever there's no
  // current song. Force immersive mode off whenever there's nothing to show,
  // so a stale "immersive" flag from a previous session (or playback
  // stopping while immersive) never leaves the user stranded.
  // On natural queue completion (#1380), preserve immersive mode while
  // completedSession is active so the user sees the Session Wrap screen.
  $effect(() => {
    if (!playerStore.currentSong && !playerStore.completedSession) {
      windowLayoutStore.exitImmersiveMode();
    }
  });

  // Collection/Playlists/Lyrics are hidden from the sidebar while they have
  // nothing to show (navigationStore.libraryTabsAvailable /
  // playlistsTabAvailable). If the last watched folder is removed while one
  // of those tabs is active, its nav button vanishes — bounce back to Home
  // rather than stranding the user on a tab they can no longer reach.
  $effect(() => {
    if (navigationStore.activeTabStranded) {
      navigationStore.activeTab = "home";
    }
  });

  // Pointer drag resizing for Sidebar (start-to-end increase)
  function startResizeSidebar(e: PointerEvent) {
    e.preventDefault();
    isResizingSidebar = true;
    const startX = e.clientX;
    const startWidth = windowLayoutStore.sidebarWidth;
    const rtl = i18n.isRtl;

    function onPointerMove(moveEvent: PointerEvent) {
      const delta = inlineResizeDelta(moveEvent.clientX - startX, "start", rtl);
      let newWidth = startWidth + delta;
      if (newWidth < 120) {
        newWidth = SIDEBAR_COLLAPSED_WIDTH_PX;
      } else {
        newWidth = Math.max(SIDEBAR_MIN_WIDTH_PX, Math.min(SIDEBAR_MAX_WIDTH_PX, newWidth));
      }
      windowLayoutStore.setSidebarWidth(newWidth);
    }

    function onPointerUp() {
      isResizingSidebar = false;
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
    }

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
  }

  // Accessible keyboard resizing for Sidebar
  function handleSidebarKeyDown(e: KeyboardEvent) {
    const step = inlineArrowResizeStep(e.key, PANEL_RESIZE_STEP_PX, "start", i18n.isRtl);
    if (step === 0) return;
    e.preventDefault();
    e.stopPropagation();
    const currentWidth = windowLayoutStore.sidebarWidth;
    if (step < 0) {
      if (currentWidth === SIDEBAR_MIN_WIDTH_PX) {
        windowLayoutStore.setSidebarWidth(SIDEBAR_COLLAPSED_WIDTH_PX);
      } else if (currentWidth > SIDEBAR_MIN_WIDTH_PX) {
        windowLayoutStore.setSidebarWidth(Math.max(SIDEBAR_MIN_WIDTH_PX, currentWidth + step));
      }
    } else {
      if (currentWidth === SIDEBAR_COLLAPSED_WIDTH_PX) {
        windowLayoutStore.setSidebarWidth(SIDEBAR_MIN_WIDTH_PX);
      } else {
        windowLayoutStore.setSidebarWidth(Math.min(SIDEBAR_MAX_WIDTH_PX, currentWidth + step));
      }
    }
  }
</script>

<IconDefaults>
  <!-- The shell fills the window exactly and never scrolls; panes scroll in their own
       containers. overflow-clip rather than overflow-hidden: a hidden box is still a scroll
       container, so scrollIntoView can scroll it when an inner list can't scroll far enough,
       which left the whole UI shifted up with a gap at the bottom (#2600). -->
  <div class="relative flex flex-col h-screen overflow-clip bg-brand-main">
    {#if windowLayoutStore.isMiniplayer}
      <div class="w-full h-full">
        <Miniplayer />
      </div>
    {:else if windowLayoutStore.isPlaybarOnlyMode}
      <!-- Playbar-only mode: the window is too short to show anything else,
         including the immersive cover view. Renders PlayerBar unconditionally
         (it already has a graceful "not playing" state) so the user never
         sees a blank window when it's squashed short. When in this mode,
         the chrome around the playbar (margins, borders, rounded pill corners,
         and floating drop shadow) is removed so it fills the window edge-to-edge. -->
      <div class="w-full h-full flex flex-col">
        <PlayerBar />
      </div>
    {:else}
      <!-- 3D Flip Container fills the full window height; the PlayerBar floats
         on top of it (absolute, below) so scrolled content passes underneath
         the glass footer instead of stopping above it. -->
      <div
        class={[
          "flex-1 relative overflow-hidden flip-perspective",
          {
            "no-3d": themeStore.gpuCompositing === false || prefersReducedMotion(),
            "instant-layout": instantLayout,
          },
        ]}
      >
        <!-- Inner Card Wrapper -->
        <div
          class={[
            "w-full h-full relative flip-card",
            { flipped: windowLayoutStore.effectiveImmersiveMode },
          ]}
        >
          <!-- FRONT FACE: Normal App Layout -->
          <div
            class="flip-face flip-front flex flex-col {windowLayoutStore.effectiveImmersiveMode
              ? 'pointer-events-none'
              : 'pointer-events-auto'}"
          >
            <!-- Top Navigation Ribbon -->
            <div class="relative flex-shrink-0 z-50 overflow-visible">
              <TopNavigation />
              {#if themeStore.activeAddon?.topOverlayEntry}
                <AddonOverlay addon={themeStore.activeAddon} slot="top" />
              {/if}
            </div>
            {#if themeStore.activeAddon?.cornerOverlayEntry}
              <AddonOverlay addon={themeStore.activeAddon} slot="corner" />
            {/if}
            {#if themeStore.activeAddon?.bottomCornerOverlayEntry}
              <AddonOverlay addon={themeStore.activeAddon} slot="bottom-corner" />
            {/if}

            <!-- Main Grid Layout -->
            <div class="relative flex flex-1 overflow-hidden">
              <!-- Left Sidebar -->
              {#if windowLayoutStore.sidebarOpen}
                <div
                  transition:slide={{ axis: "x", duration: instantLayout ? 0 : PANEL_SLIDE_MS }}
                  class="h-full flex-shrink-0 flex overflow-hidden"
                >
                  <Sidebar
                    width={effectiveSidebarWidth}
                    resizing={isResizingSidebar}
                    reserveDockSpace={dockCoversSidebar}
                  />

                  <!-- Left Resize Handle: hidden while auto-collapsed — dragging
                     from a visually-64px rail would otherwise jump using the
                     real (larger) stored sidebarWidth as the drag's starting
                     point. Widening the window is the way out. -->
                  {#if !windowLayoutStore.isSidebarAutoCollapsed}
                    <!-- svelte-ignore a11y_no_noninteractive_tabindex — focusable separator with arrow-key resizing (ARIA separator pattern), which Svelte counts as non-interactive -->
                    <!-- svelte-ignore a11y_no_noninteractive_element_interactions — focusable separator with arrow-key resizing (ARIA separator pattern), which Svelte counts as non-interactive -->
                    <div
                      role="separator"
                      aria-valuenow={windowLayoutStore.sidebarWidth}
                      aria-valuemin={SIDEBAR_COLLAPSED_WIDTH_PX}
                      aria-valuemax={SIDEBAR_MAX_WIDTH_PX}
                      aria-label={i18n.t("topNav.resizeSidebar")}
                      tabindex="0"
                      class="relative w-1 bg-brand-border hover:bg-brand-accent/50 active:bg-brand-accent cursor-col-resize transition-colors self-stretch flex-shrink-0 z-30 touch-none focus:outline-none focus:bg-brand-accent"
                      onpointerdown={startResizeSidebar}
                      onkeydown={handleSidebarKeyDown}
                    >
                      <!-- Expanded hover/touch area wrapper -->
                      <div class="absolute start-0 -end-2 top-0 bottom-0 cursor-col-resize"></div>
                    </div>
                  {/if}
                </div>
              {/if}

              <!-- Central Content Area -->
              <main
                class="@container relative flex-1 bg-brand-main overflow-hidden flex flex-col"
                style:--dock-content-inset={dockVisible
                  ? `${PLAYER_DOCK_CONTENT_RESERVE_PX}px`
                  : null}
              >
                <AreaPatternLayer area="centralView" />
                <ReadOnlyLibraryBanner />
                {@render children()}
                <DeviceSyncDrawer />
                <FileFailuresModal />
              </main>

              <!-- Right Contextual Panel: docked, or a notch plus hover overlay when unpinned -->
              <RightPanelHost instant={instantLayout} {dockVisible} />
            </div>
          </div>

          <!-- BACK FACE: Immersive Dedicated Album Artwork Screen -->
          <div
            class="@container flip-face flip-back overflow-hidden bg-brand-main relative select-none {!windowLayoutStore.effectiveImmersiveMode
              ? 'pointer-events-none'
              : 'pointer-events-auto'}"
          >
            <!-- Immersive Ambient Background: a soft layered-ellipse SVG gradient
               tinted from the current song's artwork colors (see
               immersiveAmbientSvg above). Renders the same, cheaply, on every
               platform — no CSS blur()/backdrop-filter involved. Keyed on
               song id so a track change destroys the old layer and mounts a
               new one; Svelte plays both transitions concurrently, giving a
               genuine cross-dissolve rather than a hard cut. -->
            {#if playerStore.currentSong || playerStore.completedSession}
              {#key playerStore.currentSong?.id ?? playerStore.completedSession?.completedAt}
                <div
                  class="absolute inset-0 z-0 opacity-30 pointer-events-none immersive-ambient"
                  transition:fade={{ duration: 300 }}
                >
                  {@html immersiveAmbientSvg}
                </div>
              {/key}
            {/if}

            <!-- Immersive Views: visualizers own the full edge-to-edge stage with
               metadata floating on top, while cover/session-wrap/empty states
               center inside outer margins and dock clearance (h-20 + bottom-4 ≈ 96px). -->
            {#if playerStore.currentSong && windowLayoutStore.immersiveView === "visualizer"}
              <ImmersiveVisualizer
                active={windowLayoutStore.effectiveImmersiveMode &&
                  windowLayoutStore.immersiveView === "visualizer"}
              />
            {:else}
              <div
                class="relative z-10 flex flex-col md:flex-row items-center gap-12 w-full h-full justify-center pt-8 px-4 xs:px-8 pb-32"
              >
                {#if playerStore.currentSong}
                  <ImmersiveCover />
                {:else if playerStore.completedSession}
                  <!-- Immersive Session Wrap Screen (#1380) -->
                  <ImmersiveSessionWrap session={playerStore.completedSession} />
                {:else}
                  <div class="flex flex-col items-center justify-center text-center">
                    <Music class="w-16 h-16 text-brand-text-secondary mb-4 animate-pulse" />
                    <h2 class="text-2xl font-bold text-brand-text-primary">
                      {i18n.t("playerBar.notPlaying")}
                    </h2>
                    <p class="text-sm text-brand-text-secondary mt-1">
                      {i18n.t("immersive.emptyStateText")}
                    </p>
                  </div>
                {/if}
              </div>
            {/if}

            <!-- Song progress (#3226): along the window's bottom edge in every immersive view
               with a song, shown only while the dock is tucked away. The dock carries its own
               seek bar, so the two never appear together. The strip's thickness follows this
               face's width, which is why the face is an `@container`. -->
            {#if windowLayoutStore.effectiveImmersiveMode}
              <div
                data-testid="immersive-progress"
                class="pointer-events-none absolute inset-x-0 bottom-0 z-20 transition-opacity duration-200 ease-out {immersiveDock.isHidden
                  ? 'opacity-100'
                  : 'opacity-0'}"
              >
                <SongProgressStrip
                  variant="stage"
                  song={playerStore.currentSong}
                  positionNanosec={playerStore.positionNanosec}
                />
              </div>
            {/if}
          </div>
        </div>
      </div>

      <!-- Floating PlayDock: inset from all edges (not flush) so it reads as a
         floating glass dock, and the content behind it can still scroll
         underneath the gap for the blur to have something to blur. Hidden
         whenever there's no current song, so it doesn't linger showing
         "Nothing playing" after the queue ends.
         pointer-events-none on both positioning/motion wrappers so the transparent
         wings beside the max-w-[1200px] PlayerBar pill on wide windows never
         swallow clicks on the sidebar, resize dividers, or main content; PlayerBar
         re-enables pointer-events-auto on the pill itself, and events still
         bubble to `{@attach immersiveDock.attach}`. -->
      {#if dockVisible}
        <div
          class="absolute inset-x-4 bottom-4 z-40 pointer-events-none"
          data-testid="player-dock-zone"
          {@attach immersiveDock.attach}
        >
          <div
            data-testid="immersive-dock-motion"
            class={["immersive-dock", { "immersive-dock-hidden": immersiveDock.isHidden }]}
          >
            <PlayerBar />
          </div>
        </div>
      {/if}
    {/if}

    <!-- Drag-and-drop overlay: shown while the OS reports a file/folder drag
       hovering the window (native `dragDropEnabled` events, not HTML5 DnD).
       Purely visual — pointer-events-none so it never intercepts the drop
       itself, which the window-level listener in +layout.svelte handles. -->
    {#if openerStore.isDragActive}
      <div
        class="absolute inset-0 z-[100] flex items-center justify-center modal-scrim [--surface-tint:var(--color-brand-main)] border-4 border-dashed border-brand-accent pointer-events-none select-none"
        transition:fly={{ duration: 150 }}
      >
        <div class="flex flex-col items-center gap-3 text-center px-8">
          <UploadCloud class="w-14 h-14 text-brand-accent" />
          <p class="text-2xl font-bold text-brand-text-primary">
            {openerStore.isShiftHeld
              ? i18n.t("dragDrop.overlayAppendTitle", {}, "Drop to append to queue")
              : i18n.t("dragDrop.overlayReplaceTitle", {}, "Drop to replace queue & play")}
          </p>
          <p class="text-sm text-brand-text-secondary">
            {openerStore.isShiftHeld
              ? i18n.t("dragDrop.overlayAppendHint", {}, "Playback won't be interrupted")
              : i18n.t("dragDrop.overlayReplaceHint", {}, "Hold Shift to append instead")}
          </p>
        </div>
      </div>
    {/if}
  </div>

  {#if shortcutsModalOpen}
    <KeyboardShortcutsModal onClose={() => (shortcutsModalOpen = false)} />
  {/if}

  {#if tagEditorStore.target !== null}
    {const t = $derived(tagEditorStore.target)}
    {#key tagEditorStore.openSeq}
      <TagEditor
        songId={t.kind === "song" ? t.songId : undefined}
        filePath={t.kind === "file" ? t.filePath : undefined}
        fileName={t.kind === "file" ? t.fileName : undefined}
        folderPath={t.kind === "file" ? t.folderPath : undefined}
        folderName={t.kind === "file" ? t.folderName : undefined}
        source={t.kind === "file" ? t.source : undefined}
        onClose={() => tagEditorStore.close()}
        onSave={tagEditorStore.onSaved}
      />
    {/key}
  {/if}

  {#if radioStore.editingStation !== null}
    <AddStationModal
      station={radioStore.editingStation}
      onSaved={radioStore.editingStationOnSaved}
      onClose={() => radioStore.closeStationEditor()}
    />
  {/if}

  {#if welcomeStore.initialized && !welcomeStore.hasSeen}
    <WelcomeScreen onDone={() => welcomeStore.markSeen()} />
  {/if}

  {#if updateModalStore.isOpen && welcomeStore.initialized && welcomeStore.hasSeen}
    <UpdateModal
      version={updateModalStore.version}
      hero={updateModalStore.hero}
      sections={updateModalStore.sections}
      releaseUrl={updateModalStore.releaseUrl}
      onClose={() => updateModalStore.dismiss()}
    />
  {/if}

  <WalkthroughOverlay />

  {#if collectionStore.activeMassRemovalIncident}
    <ConfirmDialog
      title={i18n.t("safeguard.dialogTitle", {}, "Folder or drive missing?")}
      message={i18n.plural(
        "safeguard.dialogMessage",
        collectionStore.activeMassRemovalIncident.missing_count,
        {
          total: i18n.formatNumber(collectionStore.activeMassRemovalIncident.total_count),
          folder: collectionStore.activeMassRemovalIncident.directory_path,
        },
      )}
      confirmLabel={i18n.t("safeguard.confirmRemoveBtn", {}, "Remove songs")}
      cancelLabel={i18n.t("safeguard.keepSongsBtn", {}, "Keep songs")}
      danger={true}
      onConfirm={() => collectionStore.resolveActiveMassRemoval("prune")}
      onCancel={() => collectionStore.resolveActiveMassRemoval("keep")}
    />
  {/if}

  {#if collectionStore.pendingSidecarOverwrite}
    <ConfirmDialog
      title={i18n.t("artistDetail.overwriteSidecarTitle", {}, "Replace existing local artwork?")}
      message={i18n.t(
        "artistDetail.overwriteSidecarMessage",
        {
          artist: collectionStore.pendingSidecarOverwrite.artistName,
          files: collectionStore.pendingSidecarOverwrite.files.join(", "),
        },
        "Existing artwork files for {artist} ({files}) will be replaced if new images are found.",
      )}
      confirmLabel={i18n.t("artistDetail.overwriteSidecarConfirm", {}, "Replace")}
      cancelLabel={i18n.t("common.cancel", {}, "Cancel")}
      danger={true}
      onConfirm={() => {
        const artistName = collectionStore.pendingSidecarOverwrite?.artistName;
        collectionStore.pendingSidecarOverwrite = null;
        if (artistName) {
          void retrieveArtistImageTask(artistName, { overwriteSidecars: true });
        }
      }}
      onCancel={() => {
        collectionStore.pendingSidecarOverwrite = null;
      }}
    />
  {/if}

  <StationListImportDialog />
  <CoverDropConfirmModal />

  <Toast />
  <SongDragGhost />
</IconDefaults>

<style>
  .immersive-ambient :global(svg) {
    width: 100%;
    height: 100%;
    display: block;
  }

  /* Immersive PlayDock auto-hide & reappear motion (#2236):
     Animates `bottom` on the out-of-flow absolute dock container rather than
     `transform`/`opacity`/`will-change`: any transform or opacity effect node on
     an ancestor of `footer.glass-surface` creates a CSS Backdrop Root in Blink/
     WebKit and disables the dock's `backdrop-filter` acrylic blur.
     Uses a damped harmonic spring (stiffness 380, damping 26, mass 1)
     approximated with `linear()` (with a `cubic-bezier` fallback) so both
     revealing and hiding feel snappy with a subtle ~6% overshoot. */
  .immersive-dock {
    --immersive-dock-drop: 9rem;
    position: relative;
    bottom: 0;
    pointer-events: none;
    transition-property: bottom;
    transition-duration: 450ms;
    transition-timing-function: cubic-bezier(0.22, 1.15, 0.36, 1);
    transition-timing-function: var(--ease-spring);
  }

  .immersive-dock.immersive-dock-hidden {
    bottom: calc(-1 * var(--immersive-dock-drop));
    pointer-events: none;
  }

  /* An add-on's figures on the playbar don't leave with it: as the bar slides down, they move up
     by as much, and come to stand on the song progress line at the window's bottom edge. The 1rem
     is the dock zone's `bottom-4`; the clamp is `SongProgressStrip`'s `stage` thickness. */
  .immersive-dock :global([data-addon-slot="playbar"]) {
    transition: bottom 450ms var(--ease-spring);
  }
  .immersive-dock.immersive-dock-hidden :global([data-addon-slot="playbar"]) {
    bottom: calc(var(--immersive-dock-drop) - 1rem + clamp(4px, 0.35vw, 10px));
  }

  /* Override PlayerBar's pointer-events-auto while auto-hidden in immersive mode. */
  .immersive-dock.immersive-dock-hidden :global(*) {
    pointer-events: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .immersive-dock,
    .immersive-dock.immersive-dock-hidden,
    .immersive-dock :global([data-addon-slot="playbar"]) {
      transition-duration: 0ms !important;
    }
  }

  .flip-perspective {
    perspective: none;
  }

  .instant-layout :global(*) {
    transition: none !important;
  }

  .flip-card {
    transform-style: preserve-3d;
    transition: transform 0.8s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .flip-card.flipped {
    transform: rotateY(180deg);
  }

  .flip-face {
    backface-visibility: hidden;
    -webkit-backface-visibility: hidden;
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    transform: rotateY(0deg);
    /* Flat, not preserve-3d: only .flip-card needs a 3D context for the
       faces to rotate in. preserve-3d here pulled every positioned
       descendant into that shared 3D scene, where WebKitGTK depth-sorts
       coplanar layers ambiguously — sidebar items (e.g. Settings), toolbars
       and cover art randomly vanished behind their own backgrounds. */
    transform-style: flat;
    visibility: visible;
  }

  .flip-back {
    transform: rotateY(180deg);
  }

  /* Belt-and-suspenders on top of `backface-visibility: hidden`: some
     Chromium/WebView2 builds fail to honor it without hardware-accelerated
     compositing (e.g. no GPU, remote desktop, bad drivers), which leaves the
     inactive face fully painted and visible through/around the active one
     instead of hidden (#569). `visibility: hidden` is unconditional — it
     doesn't depend on 3D compositing — so it hides the idle face regardless
     of whether the browser's backface trick worked. The delay keeps it from
     hiding mid-flip; the delay is dropped when un-hiding so the face is
     ready to show the instant its flip starts. */
  .flip-perspective:not(.no-3d) .flip-card:not(.flipped) .flip-back,
  .flip-perspective:not(.no-3d) .flip-card.flipped .flip-front {
    visibility: hidden;
    transition: visibility 0s linear 0.8s;
  }

  /* Without GPU compositing (WebKitGTK with GPU rendering disabled — see
     ThemeStore.gpuCompositing), 3D transforms mirror faces and misroute
     pointer events, so the flip becomes a plain opacity cross-fade.
     `perspective` alone (with no rotation left to apply) still forces its
     subtree into a separate 3D compositing layer, which is enough to break
     WebKitGTK's backdrop-filter sampling for elements outside that subtree
     (e.g. the glass PlayerBar) — so drop it here too, not just the transform.
     The same cross-fade stands in for the flip under prefers-reduced-motion. */
  .flip-perspective.no-3d {
    perspective: none;
  }

  .no-3d .flip-card {
    transform-style: flat;
    transform: none !important;
    transition: none;
  }

  .no-3d .flip-face {
    backface-visibility: visible;
    -webkit-backface-visibility: visible;
    transform: none !important;
    transition:
      opacity 0.4s ease-in-out,
      visibility 0s linear 0s;
  }

  .no-3d .flip-front {
    opacity: 1;
    visibility: visible;
  }

  .no-3d .flip-card.flipped .flip-front {
    opacity: 0;
    visibility: hidden;
    transition-delay: 0s, 0.4s;
  }

  .no-3d .flip-back {
    opacity: 0;
    visibility: hidden;
  }

  .no-3d .flip-card:not(.flipped) .flip-back {
    transition-delay: 0s, 0.4s;
  }

  .no-3d .flip-card.flipped .flip-back {
    opacity: 1;
    visibility: visible;
  }

  :global(body) {
    margin: 0;
    padding: 0;
    overflow: hidden;
    background-color: var(--bg-main);
  }

  :global(html) {
    height: 100%;
  }
</style>
