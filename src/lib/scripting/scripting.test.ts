import { smartBuilderStore } from "../stores/smartBuilder.svelte";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { createScriptingApi, installScriptingApi, SCRIPT_API_VERSION } from "./index";
import { registerDialogHostControls } from "./dialogs";
import { createScreensController, registerScreenHook } from "./screens";
import { createWaitController } from "./wait";
import { prefs } from "../stores/prefs.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { playerStore } from "../stores/player.svelte";
import { themeStore } from "../stores/theme.svelte";
import { i18n } from "../stores/i18n.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { toastStore } from "../stores/toast.svelte";
import { welcomeStore } from "../stores/welcome.svelte";
import { walkthroughStore } from "../stores/walkthrough.svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

describe("In-app scripting API", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    delete window.__LUMINOUS_SCRIPT__;
  });

  afterEach(() => {
    delete window.__LUMINOUS_SCRIPT__;
  });

  describe("Assembly and Installation", () => {
    it("creates an API instance with expected deep controllers and version", () => {
      const api = createScriptingApi();
      expect(api.version).toBe(SCRIPT_API_VERSION);
      expect(api.navigate).toBeDefined();
      expect(api.playback).toBeDefined();
      expect(api.appearance).toBeDefined();
      expect(api.dialogs).toBeDefined();
      expect(api.wait).toBeDefined();
    });

    it("installs onto window.__LUMINOUS_SCRIPT__", () => {
      expect(window.__LUMINOUS_SCRIPT__).toBeUndefined();
      const api = installScriptingApi();
      expect(window.__LUMINOUS_SCRIPT__).toBe(api);
    });
  });

  describe("Navigation controller", () => {
    it("navigates to tab and subTab and clears detail selections", async () => {
      const api = createScriptingApi();
      navigationStore.selectedAlbumName = "Old Album";
      await api.navigate.to("collection", "albums");

      expect(navigationStore.activeTab).toBe("collection");
      expect(navigationStore.activeSubTab).toBe("albums");
      expect(navigationStore.selectedAlbumName).toBeNull();
    });

    it("navigates to album by name", async () => {
      const api = createScriptingApi();
      await api.navigate.album("Evermore", 42);

      expect(navigationStore.activeTab).toBe("collection");
      expect(navigationStore.activeSubTab).toBe("albums");
      expect(navigationStore.selectedAlbumName).toBe("Evermore");
      expect(navigationStore.pendingFocusSongId).toBe(42);
    });

    it("navigates to artist by name", async () => {
      const api = createScriptingApi();
      await api.navigate.artist("Cannons");

      expect(navigationStore.activeTab).toBe("collection");
      expect(navigationStore.activeSubTab).toBe("artists");
      expect(navigationStore.selectedArtistName).toBe("Cannons");
    });

    it("navigates to playlist by ID and auto-playlist by kind", async () => {
      const api = createScriptingApi();
      await api.navigate.playlist(12);

      expect(navigationStore.activeTab).toBe("playlists");
      expect(navigationStore.selectedPlaylistId).toBe(12);

      await api.navigate.playlist("favourites");
      expect(navigationStore.selectedAutoPlaylist?.kind).toBe("favourites");
    });

    it("navigates to settings section", async () => {
      const api = createScriptingApi();
      await api.navigate.settings("equalizer");

      expect(navigationStore.activeTab).toBe("settings");
      expect(navigationStore.settingsSubTab).toBe("equalizer");
    });
  });

  describe("Playback controller", () => {
    it("plays a song by ID and confirms playback", async () => {
      const api = createScriptingApi();
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "play_song") {
          playerStore.state = "playing";
          playerStore.currentSong = {
            id: 101,
            title: "Golden Hour",
            artist: "JVKE",
            source: "local_file",
            filetype: "MP3",
          } as any;
          return;
        }
        return null;
      });

      const song = await api.playback.play(101);
      expect(invoke).toHaveBeenCalledWith("play_song", { songId: 101 });
      expect(song.id).toBe(101);
      expect(song.title).toBe("Golden Hour");
    });

    it("searches and plays a song by title and artist selector", async () => {
      const api = createScriptingApi();
      const mockSong = {
        id: 202,
        title: "Fire for You",
        artist: "Cannons",
        source: "local_file",
        filetype: "FLAC",
      } as any;

      vi.mocked(invoke).mockImplementation(async (cmd: string, args: any) => {
        if (cmd === "search_songs") {
          return [mockSong];
        }
        if (cmd === "play_song") {
          playerStore.state = "playing";
          playerStore.currentSong = mockSong;
          return;
        }
        return null;
      });

      const song = await api.playback.play({ title: "Fire for You", artist: "Cannons" });
      expect(invoke).toHaveBeenCalledWith("search_songs", { query: "Fire for You", limit: 100 });
      expect(invoke).toHaveBeenCalledWith("play_song", { songId: 202 });
      expect(song.id).toBe(202);
    });

    it("pauses, resumes, and seeks playback", async () => {
      const api = createScriptingApi();
      playerStore.state = "playing";

      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "pause") {
          playerStore.state = "paused";
        } else if (cmd === "resume") {
          playerStore.state = "playing";
        }
      });

      await api.playback.pause();
      expect(invoke).toHaveBeenCalledWith("pause");
      expect(playerStore.state).toBe("paused");

      await api.playback.resume();
      expect(invoke).toHaveBeenCalledWith("resume");
      expect(playerStore.state).toBe("playing");

      await api.playback.seek(45.5);
      expect(invoke).toHaveBeenCalledWith("seek_to", { positionNanosec: 45500000000 });
    });

    it("returns a snapshot of playback status", () => {
      const api = createScriptingApi();
      playerStore.state = "playing";
      playerStore.volume = 0.85;

      const status = api.playback.status();
      expect(status.state).toBe("playing");
      expect(status.volume).toBe(0.85);
    });

    const stationSong = {
      id: 900,
      title: "Jazz FM91",
      artist: "Canada",
      genre: "jazz,smooth jazz",
      url: "https://jazz.fm",
      bitrate: 128,
      path: "radio://uuid-jazz",
      source: "radio_browser",
      filetype: "STREAM",
    } as any;

    it("reports the playing station in the status snapshot, and none for a song", () => {
      const api = createScriptingApi();
      playerStore.currentSong = stationSong;
      expect(api.playback.status().current_station).toEqual({
        uuid: "uuid-jazz",
        name: "Jazz FM91",
        homepage: "https://jazz.fm",
        tags: "jazz,smooth jazz",
        country: "Canada",
        bitrate: 128,
      });

      playerStore.currentSong = {
        id: 1,
        title: "Song",
        source: "local_file",
        path: "/a.mp3",
      } as any;
      expect(api.playback.status().current_station).toBeUndefined();
    });

    it("plays a station by name and resolves once the backend reports it playing", async () => {
      const api = createScriptingApi();
      playerStore.state = "stopped";
      playerStore.currentSong = undefined;
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "query_radio_directory") {
          return [
            { stationuuid: "uuid-other", name: "Jazz FM91 Extra", playable: true },
            { stationuuid: "uuid-jazz", name: "Jazz FM91", playable: true },
          ];
        }
        if (cmd === "play_radio_station") {
          playerStore.state = "playing";
          playerStore.currentSong = stationSong;
          return stationSong;
        }
        return null;
      });

      const station = await api.playback.playStation({ name: "jazz fm91" });
      expect(invoke).toHaveBeenCalledWith("play_radio_station", { stationuuid: "uuid-jazz" });
      expect(station.uuid).toBe("uuid-jazz");
      expect(station.name).toBe("Jazz FM91");
    });

    it("plays a pruned station by uuid from its stored row", async () => {
      const api = createScriptingApi();
      playerStore.state = "stopped";
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "play_radio_station") {
          playerStore.state = "playing";
          playerStore.currentSong = stationSong;
        }
        return null;
      });

      await expect(api.playback.playStation("uuid-jazz")).resolves.toMatchObject({
        uuid: "uuid-jazz",
      });
    });

    it("rejects a station the engine can't play without trying it", async () => {
      const api = createScriptingApi();
      vi.mocked(invoke).mockImplementation(async (cmd: string) =>
        cmd === "get_radio_directory_station"
          ? { stationuuid: "uuid-hls", name: "HLS Radio", playable: false }
          : null,
      );

      await expect(api.playback.playStation("uuid-hls")).rejects.toThrow("can't play");
      expect(invoke).not.toHaveBeenCalledWith("play_radio_station", expect.anything());
    });

    it("rejects a name that matches no station", async () => {
      const api = createScriptingApi();
      vi.mocked(invoke).mockResolvedValue([]);
      await expect(api.playback.playStation({ name: "Nowhere FM" })).rejects.toThrow(
        'No station matching "Nowhere FM"',
      );
    });
  });

  describe("Appearance controller", () => {
    it("sets theme, color scheme, and locale", async () => {
      const api = createScriptingApi();

      const setThemeSpy = vi
        .spyOn(themeStore, "setTheme")
        .mockImplementation(async (id: string) => {
          themeStore.activeThemeId = id;
        });
      const setColorSchemeSpy = vi
        .spyOn(themeStore, "setColorSchemeMode")
        .mockImplementation(async (mode) => {
          themeStore.colorSchemeMode = mode;
        });
      const setLocaleSpy = vi.spyOn(i18n, "setLocale").mockImplementation(async (locale) => {
        i18n.currentLocale = locale;
      });

      await api.appearance.setTheme("dynamic-artwork");
      expect(setThemeSpy).toHaveBeenCalledWith("dynamic-artwork");
      expect(themeStore.activeThemeId).toBe("dynamic-artwork");

      await api.appearance.setColorScheme("light");
      expect(setColorSchemeSpy).toHaveBeenCalledWith("light");
      expect(themeStore.colorSchemeMode).toBe("light");

      await api.appearance.setLocale("fr-CA");
      expect(setLocaleSpy).toHaveBeenCalledWith("fr-CA");
      expect(i18n.currentLocale).toBe("fr-CA");
    });

    it("rejects a locale the app doesn't ship without touching the current one", async () => {
      const api = createScriptingApi();
      const setLocaleSpy = vi.spyOn(i18n, "setLocale");
      await expect(api.appearance.setLocale("xx-YY")).rejects.toThrow(
        /Unknown locale "xx-YY"; supported: .*fr-CA/,
      );
      expect(setLocaleSpy).not.toHaveBeenCalled();
    });

    it("sets window layout dimensions and panel toggles", async () => {
      const api = createScriptingApi();

      await api.appearance.setLayout({
        sidebarOpen: false,
        rightPanelOpen: true,
        sidebarWidth: 280,
      });

      expect(windowLayoutStore.sidebarOpen).toBe(false);
      expect(windowLayoutStore.rightPanelOpen).toBe(true);
      expect(windowLayoutStore.sidebarWidth).toBe(280);
    });

    it("toggles immersive mode only when it differs from the requested state", async () => {
      const api = createScriptingApi();
      windowLayoutStore.immersiveMode = false;
      windowLayoutStore.immersiveView = "visualizer";

      // Entering immersive mode without immersiveView resets stale visualizer state to "cover"
      await api.appearance.setLayout({ immersive: true });
      expect(windowLayoutStore.immersiveMode).toBe(true);
      expect(windowLayoutStore.immersiveView).toBe("cover");

      // Switching immersiveView in place while already immersive
      await api.appearance.setLayout({ immersive: true, immersiveView: "visualizer" });
      expect(windowLayoutStore.immersiveMode).toBe(true);
      expect(windowLayoutStore.immersiveView).toBe("visualizer");

      await api.appearance.setLayout({ immersive: false });
      expect(windowLayoutStore.immersiveMode).toBe(false);
    });
  });

  describe("Dialogs controller", () => {
    it("dismisses every toast regardless of its text", async () => {
      const api = createScriptingApi();
      toastStore.show("Hello", "info");
      toastStore.show("Bonjour", "info");
      expect(toastStore.messages.length).toBe(2);

      await api.dialogs.dismissToasts();
      expect(toastStore.messages.length).toBe(0);
    });

    it("suppresses new toasts while paused and resumes afterwards", async () => {
      const api = createScriptingApi();
      toastStore.show("Existing", "info");
      expect(toastStore.messages.length).toBe(1);

      await api.dialogs.setToastsPaused(true);
      expect(toastStore.messages.length).toBe(0);

      toastStore.show("During capture", "info");
      toastStore.show("Error during capture", "error");
      expect(toastStore.messages.length).toBe(0);

      await api.dialogs.setToastsPaused(false);
      toastStore.show("After capture", "info");
      expect(toastStore.messages.length).toBe(1);
      await api.dialogs.dismissToasts();
    });

    it("integrates with registered dialog host controls", async () => {
      const api = createScriptingApi();
      let shortcutsOpen = false;
      let tagEditorSong: number | null = null;

      registerDialogHostControls({
        openShortcuts: () => {
          shortcutsOpen = true;
        },
        openTagEditor: (id) => {
          tagEditorSong = id;
        },
        closeAll: () => {
          shortcutsOpen = false;
          tagEditorSong = null;
        },
        isShortcutsOpen: () => shortcutsOpen,
        isTagEditorOpen: () => tagEditorSong !== null,
      });

      await api.dialogs.openShortcuts();
      expect(shortcutsOpen).toBe(true);

      await api.dialogs.openTagEditor(77);
      expect(tagEditorSong).toBe(77);

      await api.dialogs.closeAll();
      expect(shortcutsOpen).toBe(false);
      expect(tagEditorSong).toBeNull();
    });

    it("controls welcome and walkthrough states", () => {
      const api = createScriptingApi();

      api.dialogs.welcome.show();
      expect(welcomeStore.hasSeen).toBe(false);

      api.dialogs.welcome.dismiss();
      expect(welcomeStore.hasSeen).toBe(true);

      const startSpy = vi.spyOn(walkthroughStore, "start").mockImplementation(() => {});
      const stopSpy = vi.spyOn(walkthroughStore, "finish").mockImplementation(() => {});
      const nextSpy = vi.spyOn(walkthroughStore, "next").mockImplementation(() => {});

      api.dialogs.walkthrough.start();
      expect(startSpy).toHaveBeenCalledWith("full");

      api.dialogs.walkthrough.next();
      expect(nextSpy).toHaveBeenCalled();

      api.dialogs.walkthrough.stop();
      expect(stopSpy).toHaveBeenCalled();
    });
  });

  describe("Wait controller", () => {
    it("waits for state condition", async () => {
      const api = createScriptingApi();
      let condition = false;

      setTimeout(() => {
        condition = true;
      }, 50);

      await api.wait.forState(() => condition, 1000);
      expect(condition).toBe(true);
    });

    it("times out if condition is never satisfied", async () => {
      const api = createScriptingApi();
      await expect(api.wait.forState(() => false, 50)).rejects.toThrow(
        "Timed out waiting for state condition",
      );
    });
  });

  describe("View controller", () => {
    it("sets view and seekbar modes idempotently", async () => {
      const api = createScriptingApi();
      await api.view.setViewModes({ albums: "rows", genres: "rows" });
      await api.view.setViewModes({ albums: "rows" });
      expect(prefs.albumsViewMode).toBe("rows");
      expect(prefs.genreCardsViewMode).toBe("rows");

      await api.view.setViewModes({ albums: "cards", genres: "cards" });
      expect(prefs.albumsViewMode).toBe("cards");
      expect(prefs.genreCardsViewMode).toBe("cards");

      await api.view.setSeekbarMode("bands");
      await api.view.setSeekbarMode("bands");
      expect(prefs.seekBarMode).toBe("bands");
      await api.view.setSeekbarMode("waveform");
      expect(prefs.seekBarMode).toBe("waveform");
    });

    it("shows and hides a song-table column, naming valid columns for an unknown one", async () => {
      const api = createScriptingApi();
      await api.view.setColumnVisible("initial_key", true);
      expect(collectionStore.visibleColumns.initial_key).toBe(true);
      await api.view.setColumnVisible("initial_key", true);
      expect(collectionStore.visibleColumns.initial_key).toBe(true);
      await api.view.setColumnVisible("initial_key", false);
      expect(collectionStore.visibleColumns.initial_key).toBe(false);
      await expect(api.view.setColumnVisible("nope" as never, true)).rejects.toThrow(
        /Unknown song-table column "nope"/,
      );
    });

    it("opens the smart-playlist builder with the given rules", async () => {
      const api = createScriptingApi();
      await api.view.openSmartPlaylistBuilder([{ field: "year", op: ">=", value: "1980" }]);
      expect(smartBuilderStore.isOpen).toBe(true);
      expect(smartBuilderStore.rules).toEqual([{ field: "year", op: ">=", value: "1980" }]);

      await api.dialogs.closeAll();
      expect(smartBuilderStore.isOpen).toBe(false);
    });

    it("navigates to the Playlists sub-tabs", async () => {
      const api = createScriptingApi();
      await api.navigate.to("playlists", "auto");
      expect(navigationStore.activeTab).toBe("playlists");
      expect(navigationStore.playlistsSubTab).toBe("auto");
    });
  });

  describe("Screens controller", () => {
    it("calls a registered screen hook and stops after it unregisters", async () => {
      const api = createScriptingApi();
      const seen: string[] = [];
      const off = registerScreenHook("search", async (q) => {
        seen.push(q);
      });

      await api.screens.search("evan");
      expect(seen).toEqual(["evan"]);

      off();
      await expect(api.screens.search("x")).rejects.toThrow(
        /needs the top navigation bar on screen/,
      );
    });

    it("closeAll closes the search dropdown when the search box is on screen", async () => {
      const api = createScriptingApi();
      let closed = 0;
      const off = registerScreenHook("closeSearch", () => {
        closed++;
      });

      await api.dialogs.closeAll();
      expect(closed).toBe(1);

      off();
      await api.dialogs.closeAll();
      expect(closed).toBe(1);
    });

    it("passes sort requests to the Collection view's hook", async () => {
      const api = createScreensController(createWaitController());
      const seen: unknown[][] = [];
      const off = registerScreenHook("setSort", (...args) => {
        seen.push(args);
      });

      await api.setSort("albums", "year", false);
      expect(seen).toEqual([["albums", "year", false]]);
      off();
    });

    it("says which screen to open when its hook is missing", async () => {
      const api = createScriptingApi();
      await expect(api.screens.openAlbumEditor()).rejects.toThrow(/navigate\.album first/);
    });
  });

  describe("Window controller", () => {
    it("invokes set_window_size with target dimensions and scale", async () => {
      const api = createScriptingApi();
      await api.window.setSize({ width: 1280, height: 800, scale: 1.0 });

      expect(invoke).toHaveBeenCalledWith("set_window_size", {
        width: 1280,
        height: 800,
        scale: 1.0,
        inner: undefined,
      });
    });

    it("allows partial dimensions and scale", async () => {
      const api = createScriptingApi();
      await api.window.setSize({ scale: 1.5, inner: true });

      expect(invoke).toHaveBeenCalledWith("set_window_size", {
        width: undefined,
        height: undefined,
        scale: 1.5,
        inner: true,
      });
    });

    it("invokes get_window_scale to retrieve host DPI scale", async () => {
      const api = createScriptingApi();
      vi.mocked(invoke).mockResolvedValueOnce(1.5);
      const scale = await api.window.getScale();
      expect(invoke).toHaveBeenCalledWith("get_window_scale");
      expect(scale).toBe(1.5);
    });
  });

  describe("Wait controller - visualsSettled", () => {
    it("resolves cleanly when no track is loaded and no media elements exist", async () => {
      const api = createScriptingApi();
      playerStore.currentSong = undefined;
      themeStore.activeThemeId = "system";

      await expect(api.wait.visualsSettled(1000)).resolves.toBeUndefined();
    });

    it("waits for dynamic artwork color extraction if dynamic-artwork theme is active", async () => {
      const api = createScriptingApi();
      playerStore.currentSong = { id: 1, title: "Test Song" } as any;
      themeStore.activeThemeId = "dynamic-artwork";
      themeStore.isExtractingArtworkColors = true;

      let settled = false;
      const promise = api.wait.visualsSettled(2000).then(() => {
        settled = true;
      });

      expect(settled).toBe(false);
      themeStore.isExtractingArtworkColors = false;

      await promise;
      expect(settled).toBe(true);
    });

    it("waits for seekbar waveform loading to complete", async () => {
      const api = createScriptingApi();
      playerStore.currentSong = { id: 1, title: "Test Song" } as any;
      themeStore.activeThemeId = "system";

      const seekbarEl = document.createElement("div");
      seekbarEl.setAttribute("data-waveform-container", "");
      seekbarEl.setAttribute("data-waveform-loading", "true");
      document.body.appendChild(seekbarEl);

      let settled = false;
      const promise = api.wait.visualsSettled(2000).then(() => {
        settled = true;
      });

      expect(settled).toBe(false);
      seekbarEl.setAttribute("data-waveform-loading", "false");

      await promise;
      expect(settled).toBe(true);
      document.body.removeChild(seekbarEl);
    });

    it("awaits HTMLImageElement decoding", async () => {
      const api = createScriptingApi();
      playerStore.currentSong = undefined;
      themeStore.activeThemeId = "system";

      const img = document.createElement("img");
      let decoded = false;
      Object.defineProperty(img, "complete", { value: true, configurable: true });
      Object.defineProperty(img, "naturalWidth", { value: 300, configurable: true });
      img.decode = vi.fn().mockImplementation(async () => {
        decoded = true;
      });
      document.body.appendChild(img);

      await api.wait.visualsSettled(1000);
      expect(decoded).toBe(true);
      document.body.removeChild(img);
    });

    describe("when a step never finishes", () => {
      beforeEach(() => {
        vi.useFakeTimers();
        playerStore.currentSong = undefined;
        themeStore.activeThemeId = "system";
      });

      afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
        vi.useRealTimers();
        document.body.replaceChildren();
      });

      /** Runs `visualsSettled(timeoutMs)` and records how it ended and after how long. */
      function track(timeoutMs: number) {
        const startedAt = Date.now();
        const run: { outcome?: string; elapsedMs?: number } = {};
        const finish = (outcome: string) => {
          run.outcome = outcome;
          run.elapsedMs = Date.now() - startedAt;
        };
        createWaitController()
          .visualsSettled(timeoutMs)
          .then(
            () => finish("resolved"),
            (err: Error) => finish(err.message),
          );
        return run;
      }

      function addImage(props: { complete: boolean; naturalWidth: number }) {
        const img = document.createElement("img");
        Object.defineProperty(img, "complete", { value: props.complete });
        Object.defineProperty(img, "naturalWidth", { value: props.naturalWidth });
        img.decode = vi.fn(() => new Promise<void>(() => {}));
        document.body.appendChild(img);
        return img;
      }

      it("rejects at the deadline when a hidden window paints no frames", async () => {
        vi.stubGlobal("requestAnimationFrame", () => 0);
        vi.spyOn(document, "hidden", "get").mockReturnValue(true);

        const run = track(1000);
        await vi.advanceTimersByTimeAsync(999);
        expect(run.outcome).toBeUndefined();
        await vi.advanceTimersByTimeAsync(1);

        expect(run.elapsedMs).toBe(1000);
        expect(run.outcome).toContain("Timed out waiting for visuals to settle after 1000ms");
        expect(run.outcome).toContain("animation frame; the window is hidden");
      });

      it("rejects at the deadline when an image decode stalls", async () => {
        addImage({ complete: true, naturalWidth: 300 });

        const run = track(1000);
        await vi.advanceTimersByTimeAsync(1000);

        expect(run.elapsedMs).toBe(1000);
        expect(run.outcome).toContain("stuck on artwork decoding");
      });

      it("names the waveform step and leaves no polling behind", async () => {
        playerStore.currentSong = { id: 1, title: "Test Song" } as any;
        document.body.innerHTML = '<div data-waveform-loading="true"></div>';

        const run = track(1000);
        await vi.advanceTimersByTimeAsync(1000);
        expect(run.elapsedMs).toBe(1000);
        expect(run.outcome).toContain("stuck on waveform or band data");

        await vi.advanceTimersByTimeAsync(1100);
        expect(vi.getTimerCount()).toBe(0);
      });

      it("skips a lazy image that never loads, without decoding it", async () => {
        const img = addImage({ complete: false, naturalWidth: 0 });

        const run = track(10000);
        await vi.advanceTimersByTimeAsync(2100);

        expect(run.outcome).toBe("resolved");
        expect(img.decode).not.toHaveBeenCalled();
        expect(vi.getTimerCount()).toBe(0);
      });
    });
  });

  describe("Overlay controller (cursor, caption, keystroke, clear)", () => {
    let api: ReturnType<typeof createScriptingApi>;

    beforeEach(() => {
      api = createScriptingApi();
    });

    afterEach(async () => {
      await api.overlay.clear();
    });

    it("shows and hides simulated cursor", async () => {
      await api.overlay.cursor.show({ x: 200, y: 300 });

      const host = document.getElementById("luminous-capture-overlays");
      expect(host).not.toBeNull();

      const cursor = document.getElementById("luminous-capture-cursor");
      expect(cursor).not.toBeNull();
      expect(cursor?.style.display).toBe("block");
      expect(cursor?.style.transform).toContain("translate3d(199px, 299px, 0px)");

      await api.overlay.cursor.hide();
      expect(cursor?.style.display).toBe("none");
    });

    it("clamps cursor coordinates to viewport boundaries", async () => {
      await api.overlay.cursor.moveTo(-100, -50);
      const cursor = document.getElementById("luminous-capture-cursor");
      expect(cursor?.style.transform).toContain("translate3d(-1px, -1px, 0px)");

      await api.overlay.cursor.moveTo(999999, 999999);
      const expectedX = window.innerWidth - 1;
      const expectedY = window.innerHeight - 1;
      expect(cursor?.style.transform).toContain(`translate3d(${expectedX}px, ${expectedY}px, 0px)`);
    });

    it("moves cursor smoothly with durationMs", async () => {
      await api.overlay.cursor.show();
      await api.overlay.cursor.moveTo(350, 450, { durationMs: 20 });
      const cursor = document.getElementById("luminous-capture-cursor");
      expect(cursor?.style.transform).toContain("translate3d(349px, 449px, 0px)");
    });

    it("points cursor to an element center via pointTo", async () => {
      const button = document.createElement("button");
      button.id = "test-target-button";
      button.getBoundingClientRect = vi.fn().mockReturnValue({
        left: 100,
        top: 200,
        width: 80,
        height: 40,
        right: 180,
        bottom: 240,
      });
      document.body.appendChild(button);

      await api.overlay.cursor.show();
      await api.overlay.cursor.pointTo("#test-target-button");

      const cursor = document.getElementById("luminous-capture-cursor");
      // center is left 100 + 40 = 140, top 200 + 20 = 220
      // hotspot offset is (140 - 1, 220 - 1) = (139, 219)
      expect(cursor?.style.transform).toContain("translate3d(139px, 219px, 0px)");

      document.body.removeChild(button);
    });

    it("gracefully ignores non-existent selector without throwing", async () => {
      const warnSpy = vi.spyOn(console, "warn").mockImplementation(() => {});
      await expect(api.overlay.cursor.pointTo("#does-not-exist")).resolves.not.toThrow();
      expect(warnSpy).toHaveBeenCalledWith(
        expect.stringContaining('Target element not found for selector: "#does-not-exist"'),
      );
      warnSpy.mockRestore();
    });

    it("triggers visual click animation and ripple", async () => {
      await api.overlay.cursor.show({ x: 250, y: 350 });
      await api.overlay.cursor.click();

      const host = document.getElementById("luminous-capture-overlays");
      const ripples = host?.getElementsByClassName("luminous-capture-ripple");
      expect(ripples?.length).toBeGreaterThan(0);
    });

    it("scales cursor size via setScale and options", async () => {
      await api.overlay.cursor.show({ x: 100, y: 100, scale: 2 });
      const inner = document.getElementById("luminous-capture-cursor-inner");
      expect(inner?.style.transform).toBe("scale(2)");

      await api.overlay.cursor.setScale(1.5);
      expect(inner?.style.transform).toBe("scale(1.5)");

      await api.overlay.cursor.setScale(1);
      expect(inner?.style.transform).toBe("none");
    });

    it("activates, updates, and dismisses spotlight focus effect", async () => {
      await api.overlay.cursor.show({ x: 200, y: 300 });
      await api.overlay.cursor.setSpotlight(true, { radius: 180, opacity: 0.7 });

      const spotlight = document.getElementById("luminous-capture-spotlight");
      expect(spotlight).not.toBeNull();
      expect(spotlight?.style.background).toContain("180px at 200px 300px");

      await api.overlay.cursor.moveTo(250, 350);
      expect(spotlight?.style.background).toContain("180px at 250px 350px");

      await api.overlay.cursor.setSpotlight(false);
      await new Promise((resolve) => setTimeout(resolve, 350));
      expect(document.getElementById("luminous-capture-spotlight")).toBeNull();
    });

    it("displays, updates, and hides tutorial captions", async () => {
      await api.overlay.caption.show("Step 1: Explore your music library", {
        title: "Tutorial",
        position: "top",
      });

      const caption = document.getElementById("luminous-capture-caption");
      expect(caption).not.toBeNull();
      expect(caption?.style.display).toBe("block");
      expect(caption?.style.top).toBe("32px");
      expect(caption?.innerHTML).toContain("Tutorial");
      expect(caption?.innerHTML).toContain("Step 1: Explore your music library");

      // Updates in place without creating extra nodes
      await api.overlay.caption.show("Step 2: Start playback", { position: "bottom" });
      expect(caption?.style.bottom).toBe("48px");
      expect(caption?.innerHTML).toContain("Step 2: Start playback");
      expect(caption?.innerHTML).not.toContain("Tutorial");

      await api.overlay.caption.hide();
      expect(caption?.style.display).toBe("none");
    });

    it("displays and hides keystroke shortcut badges", async () => {
      await api.overlay.keystroke.show("Ctrl + Shift + P");

      const keystroke = document.getElementById("luminous-capture-keystroke");
      expect(keystroke).not.toBeNull();
      expect(keystroke?.style.display).toBe("flex");
      expect(keystroke?.innerHTML).toContain("Ctrl");
      expect(keystroke?.innerHTML).toContain("Shift");
      expect(keystroke?.innerHTML).toContain("P");
      expect(keystroke?.getElementsByTagName("kbd").length).toBe(3);

      await api.overlay.keystroke.hide();
      expect(keystroke?.style.display).toBe("none");
    });

    it("clears all overlays and detaches host element via clear()", async () => {
      await api.overlay.cursor.show({ x: 100, y: 100 });
      await api.overlay.caption.show("Testing clear");
      await api.overlay.keystroke.show("Alt + Enter");

      expect(document.getElementById("luminous-capture-overlays")).not.toBeNull();

      await api.overlay.clear();
      expect(document.getElementById("luminous-capture-overlays")).toBeNull();
    });

    it("cleans up active overlays when dialogs.closeAll() is called", async () => {
      await api.overlay.cursor.show({ x: 120, y: 120 });
      await api.overlay.caption.show("Active caption");
      expect(document.getElementById("luminous-capture-overlays")).not.toBeNull();

      await api.dialogs.closeAll();
      expect(document.getElementById("luminous-capture-overlays")).toBeNull();
    });
  });
});
