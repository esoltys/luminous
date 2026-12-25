import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { confirm } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { prefs } from "../stores/prefs.svelte";
import SettingsSources from "./SettingsSources.svelte";
import { mockIpc } from "../testing/mockIpc";

/** Whether the mocked Microsoft account is signed in, with one picked OneDrive folder. */
const onedrive = vi.hoisted(() => ({ signedIn: false }));

mockIpc((cmd: string) => {
  if (cmd === "onedrive_status") {
    return Promise.resolve({
      signedIn: onedrive.signedIn,
      displayName: null,
      email: null,
      grantedScopes: [],
      clientConfigured: true,
    });
  }
  if (cmd === "onedrive_music_folders") {
    return Promise.resolve(
      onedrive.signedIn
        ? [
            {
              id: 1,
              driveId: "d1",
              itemId: "i1",
              name: "Rock",
              path: "/Music/Rock",
              songCount: 42,
            },
          ]
        : [],
    );
  }
  if (cmd === "list_webdav_servers") {
    return Promise.resolve([
      {
        id: 1,
        name: "Nextcloud Music",
        url: "https://cloud.example.com/remote.php/webdav",
        username: "user1",
        remotePath: "/Music",
        enabled: true,
        syncStatus: "idle",
        lastSyncedAt: 1700000000,
        createdAt: 1700000000,
      },
    ]);
  }
  if (cmd === "list_subsonic_servers") {
    return Promise.resolve([
      {
        id: 7,
        name: "Home Navidrome",
        url: "https://music.example.com",
        username: "me",
        enabled: true,
        syncStatus: "idle",
        lastSyncedAt: 1700000000,
        createdAt: 1700000000,
        autoSyncEnabled: false,
        syncIntervalMinutes: 60,
        reportPlays: true,
        serverType: "navidrome",
        serverVersion: "0.53.3",
        extensions: [],
      },
    ]);
  }
  if (cmd === "check_subsonic_connection") {
    return Promise.reject("Wrong username or password");
  }
  if (cmd === "sync_subsonic_server") {
    return Promise.resolve({ added: 3, updated: 1, removed: 0, errors: 0 });
  }
  if (cmd === "get_directories") {
    return Promise.resolve([]);
  }
  if (cmd === "get_library_stats") {
    return Promise.resolve({
      total_songs: 120,
      total_albums: 10,
      total_artists: 5,
      total_filesize_bytes: 1073741824,
    });
  }
  if (cmd === "get_library_snapshot") {
    return Promise.resolve({
      songs: [],
      albums: [],
      artists: [],
      total_duration_ns: 0,
    });
  }
  if (cmd === "get_default_library") {
    return Promise.resolve({ path: null, error: null });
  }
  if (cmd === "set_default_library") {
    return Promise.reject("broken");
  }
  if (cmd === "get_all_app_settings") {
    return Promise.resolve({});
  }
  if (cmd === "sweep_artwork_to_folders") {
    return Promise.resolve({
      album_covers_exported: 2,
      artist_portraits_exported: 1,
      band_logos_exported: 1,
      banners_exported: 1,
    });
  }
  if (
    cmd === "get_loudness_analysis_progress" ||
    cmd === "get_musical_analysis_progress" ||
    cmd === "get_sync_key_hash_progress"
  ) {
    return Promise.resolve({ remaining: 0, total: 0 });
  }
});

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn().mockResolvedValue(null),
  confirm: vi.fn(),
}));

/** The card's own box: its button is an overlay sibling of the title, blurb and status. */
const cardBox = (button: HTMLElement) => button.parentElement as HTMLElement;

/** Opens a source type's detail modal from its overview card. */
async function openCard(
  utils: { findByRole: (role: string, options: { name: string }) => Promise<HTMLElement> },
  title: string,
) {
  await fireEvent.click(await utils.findByRole("button", { name: `${title} settings…` }));
}

/** Renders the page and opens the Scanning card's settings modal, where the six toggles live. */
async function renderScanningSettings() {
  const utils = render(SettingsSources);
  await openCard(utils, "Scanning");
  return utils;
}

describe("SettingsSources.svelte - overview cards", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    const { collectionStore } = await import("../stores/collection.svelte");
    collectionStore.directories = [];
  });

  it("shows one card per source type, with its modal closed", async () => {
    const { findByRole, findByText, queryByText } = render(SettingsSources);

    expect(await findByText("Library sources")).toBeInTheDocument();
    expect(await findByText("Watched folders")).toBeInTheDocument();
    expect(await findByText("Remote WebDAV")).toBeInTheDocument();
    expect(await findByText("Media servers")).toBeInTheDocument();
    expect(
      cardBox(await findByRole("button", { name: "Watched folders settings…" })),
    ).toHaveTextContent("Read/write");
    expect(
      cardBox(await findByRole("button", { name: "Remote WebDAV settings…" })),
    ).toHaveTextContent("Read-only");
    expect(
      cardBox(await findByRole("button", { name: "Media servers settings…" })),
    ).toHaveTextContent("Read-only");
    expect(queryByText("https://cloud.example.com/remote.php/webdav/Music")).toBeNull();
  });

  describe("OneDrive card", () => {
    beforeEach(async () => {
      const { onedriveStore } = await import("../stores/onedrive.svelte");
      const { onedriveMusicStore } = await import("../stores/onedriveMusic.svelte");
      onedriveStore.signedIn = false;
      onedriveMusicStore.folders = [];
    });

    it("is read-only and asks for a Microsoft sign-in first", async () => {
      onedrive.signedIn = false;
      const { findByRole } = render(SettingsSources);

      const card = cardBox(await findByRole("button", { name: "OneDrive settings…" }));
      expect(card).toHaveTextContent("Read-only");
      await waitFor(() => expect(card).toHaveTextContent("Sign in with Microsoft first"));
      expect(card.querySelector('[data-status-kind="off"]')).not.toBeNull();
    });

    it("links the sign-in line to Integrations without opening the card", async () => {
      onedrive.signedIn = false;
      const { onedriveStore } = await import("../stores/onedrive.svelte");
      const openPanel = vi.spyOn(onedriveStore, "openPanel").mockImplementation(() => {});
      const { findByRole, queryByRole } = render(SettingsSources);

      await fireEvent.click(await findByRole("button", { name: "Sign in with Microsoft first" }));

      expect(openPanel).toHaveBeenCalledOnce();
      expect(queryByRole("dialog")).toBeNull();
      openPanel.mockRestore();
    });

    it("says how many files the last scan couldn't read", async () => {
      onedrive.signedIn = true;
      const { onedriveMusicStore } = await import("../stores/onedriveMusic.svelte");
      const utils = render(SettingsSources);
      await openCard(utils, "OneDrive");
      await utils.findByText("/Music/Rock");

      onedriveMusicStore.unreadableFiles = 2;
      expect(await utils.findByText("2 files couldn't be read. Scan again later.")).toBeVisible();
      onedriveMusicStore.unreadableFiles = 0;
    });

    it("shows listing status while enumerating and transitions to reading count and errors", async () => {
      onedrive.signedIn = true;
      const { onedriveMusicStore } = await import("../stores/onedriveMusic.svelte");
      const progress = (
        overrides: Partial<Parameters<typeof onedriveMusicStore.handleProgress>[0]> = {},
      ) => ({
        toRead: 0,
        read: 0,
        added: 0,
        updated: 0,
        removed: 0,
        errors: 0,
        done: false,
        ...overrides,
      });
      const utils = render(SettingsSources);
      await openCard(utils, "OneDrive");
      await utils.findByText("/Music/Rock");

      onedriveMusicStore.handleProgress(progress());
      expect(await utils.findByText("Listing OneDrive folders…")).toBeVisible();

      onedriveMusicStore.handleProgress(progress({ toRead: 10, read: 4 }));
      expect(await utils.findByText("Reading songs: 4 of 10…")).toBeVisible();

      onedriveMusicStore.handleProgress(
        progress({ done: true, error: "OneDrive request timed out" }),
      );
      expect(await utils.findByRole("alert")).toHaveTextContent(
        "Couldn't update your OneDrive music.",
      );
      onedriveMusicStore.error = null;
    });

    it("lists the picked folders with their available songs once signed in", async () => {
      onedrive.signedIn = true;
      const utils = render(SettingsSources);

      const card = cardBox(await utils.findByRole("button", { name: "OneDrive settings…" }));
      await waitFor(() => expect(card).toHaveTextContent("1 folder"));
      await openCard(utils, "OneDrive");
      expect(await utils.findByText("/Music/Rock")).toBeInTheDocument();
      expect(utils.getByText("42 songs")).toBeInTheDocument();
      expect(utils.getByText(/Luminous never changes your OneDrive files/)).toBeInTheDocument();
      // The same row actions as a watched folder, bar the ones a drive has no use for.
      expect(
        utils.getByRole("button", { name: "Create smart playlist from folder" }),
      ).toBeInTheDocument();
      expect(utils.getByRole("button", { name: "Edit folder details" })).toBeInTheDocument();
    });
  });

  it("says None added for watched folders when there are none", async () => {
    const { findByRole } = render(SettingsSources);

    const card = await findByRole("button", { name: "Watched folders settings…" });
    expect(cardBox(card)).toHaveTextContent("None added");
  });

  it("counts folders and flags the unavailable ones", async () => {
    const { collectionStore } = await import("../stores/collection.svelte");
    collectionStore.directories = [
      { id: 1, path: "D:\\Music", nickname: "" },
      { id: 2, path: "E:\\Music", nickname: "", is_available: false },
    ] as never;
    const { findByRole } = render(SettingsSources);

    const card = await findByRole("button", { name: "Watched folders settings…" });
    expect(cardBox(card)).toHaveTextContent("2 folders, 1 unavailable");
    expect(cardBox(card).querySelector('[data-status-kind="attention"]')).not.toBeNull();
  });

  it("counts WebDAV servers without flagging one whose check has not failed", async () => {
    const { findByRole } = render(SettingsSources);

    const card = await findByRole("button", { name: "Remote WebDAV settings…" });
    await waitFor(() => expect(cardBox(card)).toHaveTextContent("1 server"));
    expect(cardBox(card).querySelector('[data-status-kind="ok"]')).not.toBeNull();
  });

  it("flags a media server whose connection check failed", async () => {
    const { findByRole } = render(SettingsSources);

    const card = await findByRole("button", { name: "Media servers settings…" });
    await waitFor(() => expect(cardBox(card)).toHaveTextContent("1 server, 1 unreachable"));
    expect(cardBox(card).querySelector('[data-status-kind="attention"]')).not.toBeNull();
  });
});

describe("SettingsSources.svelte - WebDAV section", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("lists the configured server in the Remote WebDAV modal", async () => {
    const utils = render(SettingsSources);
    await openCard(utils, "Remote WebDAV");

    expect(
      await utils.findByText("https://cloud.example.com/remote.php/webdav/Music"),
    ).toBeInTheDocument();
  });

  it("no longer offers tempo detection, which moved to General with the BPM auto-playlists (#2131)", async () => {
    const { findByText, queryByText } = render(SettingsSources);

    await findByText("Remote WebDAV");
    expect(queryByText("Detect tempo and key")).toBeNull();
  });

  it("opens WebDavModal on top of the list when clicking Add WebDAV", async () => {
    const utils = render(SettingsSources);
    await openCard(utils, "Remote WebDAV");

    await fireEvent.click(await utils.findByText("Add WebDAV…"));

    expect(await utils.findByText("Server URL")).toBeInTheDocument();
    expect(await utils.findByText("Test connection")).toBeInTheDocument();
  });

  it("disables Sync now while a background task is syncing the server", async () => {
    const { tasksStore } = await import("../stores/tasks.svelte");
    tasksStore.startTask({ id: "webdav-sync-1", label: "Syncing Nextcloud Music" });
    const utils = render(SettingsSources);
    await openCard(utils, "Remote WebDAV");

    expect(await utils.findByRole("button", { name: "Sync now" })).toBeDisabled();
    tasksStore.clearTask("webdav-sync-1");
  });
});

describe("SettingsSources.svelte - Media servers section", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("lists configured OpenSubsonic servers with their type and a disconnected status", async () => {
    const utils = render(SettingsSources);
    await openCard(utils, "Media servers");

    expect(
      await utils.findByText("https://music.example.com · navidrome 0.53.3"),
    ).toBeInTheDocument();
    expect(await utils.findByText("Disconnected (server unreachable?)")).toBeInTheDocument();
  });

  it("syncs a server and reports the stats", async () => {
    const utils = render(SettingsSources);
    await openCard(utils, "Media servers");

    const row = await utils.findByTestId("subsonic-server-row");
    await fireEvent.click(row.querySelector('button[aria-label="Sync now"]')!);

    expect(invoke).toHaveBeenCalledWith("sync_subsonic_server", { id: 7 });
    expect(
      await utils.findByText("Home Navidrome: 3 added, 1 updated, 0 removed, 0 errors"),
    ).toBeInTheDocument();
  });

  it("removes a server only after confirmation", async () => {
    vi.mocked(confirm).mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    const utils = render(SettingsSources);
    await openCard(utils, "Media servers");

    const row = await utils.findByTestId("subsonic-server-row");
    const removeBtn = row.querySelector('button[aria-label="Remove media server"]')!;

    await fireEvent.click(removeBtn);
    await waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
    expect(invoke).not.toHaveBeenCalledWith("delete_subsonic_server", expect.anything());

    await fireEvent.click(removeBtn);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_subsonic_server", { id: 7 }));
  });

  it("opens SubsonicModal when clicking Add Server", async () => {
    const utils = render(SettingsSources);
    await openCard(utils, "Media servers");

    await fireEvent.click(await utils.findByText("Add server…"));

    expect(await utils.findByText("Report plays")).toBeInTheDocument();
  });
});

describe("SettingsSources.svelte - Disk size breakdown", () => {
  it("totals music and artwork, and breaks the total down in the card's hint", async () => {
    const { collectionStore } = await import("../stores/collection.svelte");
    collectionStore.stats = {
      total_songs: 120,
      total_albums: 10,
      total_artists: 5,
      total_duration_nanosec: 0,
      total_filesize_bytes: 2 * 1073741824,
      album_art_bytes: 25 * 1048576,
      artist_art_bytes: 64 * 1048576,
      thumbnail_bytes: 11 * 1048576,
    };
    const { getByRole } = render(SettingsSources);

    const card = getByRole("button", { name: "Disk size: 2.10 GB" });
    expect(card).toHaveClass("cursor-help");
    expect(card).toHaveAccessibleDescription(
      "Music files: 2.00 GB\nAlbum art: 25.0 MB\nArtist images: 64.0 MB\nFolder art thumbnails: 11.0 MB",
    );
  });
});

describe("SettingsSources.svelte - Default library", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("offers the watched folders and shows why a link was refused, keeping the picker on None", async () => {
    const { collectionStore } = await import("../stores/collection.svelte");
    collectionStore.directories = [{ id: 1, path: "D:\\Music", nickname: "" } as never];
    const utils = render(SettingsSources);
    const { findByLabelText, findByRole } = utils;
    await openCard(utils, "Watched folders");

    const select = (await findByLabelText("Default library")) as HTMLSelectElement;
    expect([...select.options].map((o) => o.text)).toEqual(["None", "Music"]);

    await fireEvent.change(select, { target: { value: "D:\\Music" } });

    expect(invoke).toHaveBeenCalledWith("set_default_library", { path: "D:\\Music" });
    expect(await findByRole("alert")).toHaveTextContent(
      "The genre hierarchy file in D:\\Music is broken.",
    );
    expect(select.value).toBe("");
  });
});

describe("SettingsSources.svelte - Save artwork to folders", () => {
  beforeEach(() => {
    prefs.saveArtworkToFolders = false;
    vi.clearAllMocks();
  });

  it("renders the save artwork to folders toggle", async () => {
    const { findByLabelText } = await renderScanningSettings();
    const toggle = await findByLabelText("Save artwork next to your music");
    expect(toggle).toBeInTheDocument();
  });

  it("opens confirmation dialog when toggling on and triggers sweep when confirmed", async () => {
    const { findByLabelText, findByText, queryByText } = await renderScanningSettings();
    const toggle = await findByLabelText("Save artwork next to your music");
    expect(toggle).toBeInTheDocument();

    await fireEvent.click(toggle);

    // Modal should be visible
    expect(await findByText("Export artwork to music folders")).toBeInTheDocument();
    expect(await findByText("Export artwork")).toBeInTheDocument();

    // Confirm
    const confirmBtn = await findByText("Export artwork");
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(queryByText("Export artwork to music folders")).not.toBeInTheDocument();
    });
    expect(invoke).toHaveBeenCalledWith("sweep_artwork_to_folders");
  });

  it("closes confirmation dialog without enabling when cancelled", async () => {
    const { findByLabelText, findByText, queryByText } = await renderScanningSettings();
    const toggle = await findByLabelText("Save artwork next to your music");

    await fireEvent.click(toggle);
    expect(await findByText("Export artwork to music folders")).toBeInTheDocument();

    const cancelBtn = await findByText("Cancel");
    await fireEvent.click(cancelBtn);

    await waitFor(() => {
      expect(queryByText("Export artwork to music folders")).not.toBeInTheDocument();
    });
  });

  it("shows confirmation dialog before enabling Auto-Organize and respects cancellation", async () => {
    const { organizeStore } = await import("../stores/organizer.svelte");
    const setAutoOrganizeSpy = vi.spyOn(organizeStore, "setAutoOrganize");

    const { findByLabelText, findByText, queryByText, findAllByText } =
      await renderScanningSettings();
    const toggle = await findByLabelText("Auto-organize new files & tag updates");

    // Click toggle to enable
    await fireEvent.click(toggle);

    // Confirmation dialog appears
    const dialogElements = await findAllByText("Enable auto-organize");
    expect(dialogElements.length).toBeGreaterThanOrEqual(1);
    expect(setAutoOrganizeSpy).not.toHaveBeenCalled();

    // Cancel
    const cancelBtn = await findByText("Cancel");
    await fireEvent.click(cancelBtn);

    await waitFor(() => {
      expect(queryByText("Enable auto-organize")).not.toBeInTheDocument();
    });
    expect(setAutoOrganizeSpy).not.toHaveBeenCalled();
  });

  it("enables Auto-Organize when confirmed in dialog", async () => {
    const { organizeStore } = await import("../stores/organizer.svelte");
    const setAutoOrganizeSpy = vi.spyOn(organizeStore, "setAutoOrganize");

    const { findByLabelText, findByText, queryByText, findAllByText } =
      await renderScanningSettings();
    const toggle = await findByLabelText("Auto-organize new files & tag updates");

    await fireEvent.click(toggle);

    // Look for confirm button in dialog
    const confirmBtns = await findAllByText("Enable auto-organize");
    // One is dialog title, one is confirm button
    const confirmBtn = confirmBtns.find((el) => el.tagName === "BUTTON")!;
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(
        queryByText("Are you sure you want to turn on Auto-Organize?"),
      ).not.toBeInTheDocument();
    });
    expect(setAutoOrganizeSpy).toHaveBeenCalledWith(true);
  });

  it("toggles background audio integrity and provenance verification", async () => {
    const { prefs } = await import("../stores/prefs.svelte");
    const spy = vi.spyOn(prefs, "setVerifyAudioIntegrityAndProvenance");

    const { findByLabelText } = await renderScanningSettings();
    const toggle = await findByLabelText(
      "Verify audio integrity and lossless provenance in the background",
    );

    expect(toggle).toHaveAttribute("aria-checked", "false");
    await fireEvent.click(toggle);
    expect(spy).toHaveBeenCalledWith(true);
  });

  it("toggles background sync_key hashing", async () => {
    const { prefs } = await import("../stores/prefs.svelte");
    const spy = vi.spyOn(prefs, "setBackgroundSyncKeyHashing");

    const { findByLabelText } = await renderScanningSettings();
    const toggle = await findByLabelText("Compute sync keys in the background");

    expect(toggle).toHaveAttribute("aria-checked", "false");
    await fireEvent.click(toggle);
    expect(spy).toHaveBeenCalledWith(true);
  });

  it("shows sync_key hashing progress only when enabled and songs remain", async () => {
    const { prefs } = await import("../stores/prefs.svelte");
    const { syncKeyHashStore } = await import("../stores/syncKeyHash.svelte");
    prefs.backgroundSyncKeyHashing = true;
    syncKeyHashStore.remaining = 3;
    syncKeyHashStore.total = 10;

    const { findByText, findByRole, queryByText } = render(SettingsSources);
    expect(await findByText("Background sync key hashing")).toBeInTheDocument();
    const bar = await findByRole("progressbar", { name: "Background sync key hashing" });
    expect(bar).toHaveAttribute("aria-valuenow", "7");
    expect(bar).toHaveAttribute("aria-valuemax", "10");
    expect(await findByText("7 / 10 (70%)")).toBeInTheDocument();

    prefs.backgroundSyncKeyHashing = false;
    await waitFor(() => {
      expect(queryByText("Background sync key hashing")).not.toBeInTheDocument();
    });
    syncKeyHashStore.remaining = 0;
    syncKeyHashStore.total = 0;
  });

  it("groups multiple active background tasks with one shared explanation and deep links", async () => {
    const { prefs } = await import("../stores/prefs.svelte");
    const { loudnessStore } = await import("../stores/loudness.svelte");
    const { musicalAnalysisStore } = await import("../stores/musicalAnalysis.svelte");
    const { syncKeyHashStore } = await import("../stores/syncKeyHash.svelte");
    const { navigationStore } = await import("../stores/navigation.svelte");
    const openSettingsSpy = vi.spyOn(navigationStore, "openSettings");

    loudnessStore.enabled = true;
    loudnessStore.analysisRemaining = 20;
    loudnessStore.analysisTotal = 100;
    prefs.detectTempoAndKey = true;
    musicalAnalysisStore.remaining = 50;
    musicalAnalysisStore.total = 100;
    prefs.backgroundSyncKeyHashing = true;
    syncKeyHashStore.remaining = 10;
    syncKeyHashStore.total = 40;

    const { findAllByText, findByRole, getByRole } = render(SettingsSources);

    // Shared explanation appears once, not repeated per task.
    const sharedHints = await findAllByText(
      /These run in the background even when folder watching is off/,
    );
    expect(sharedHints).toHaveLength(1);

    // Each task renders a determinate progress bar.
    expect(await findByRole("progressbar", { name: "Loudness normalization" })).toHaveAttribute(
      "aria-valuenow",
      "80",
    );
    expect(getByRole("progressbar", { name: "Detect tempo and key" })).toHaveAttribute(
      "aria-valuenow",
      "50",
    );
    expect(getByRole("progressbar", { name: "Background sync key hashing" })).toHaveAttribute(
      "aria-valuenow",
      "30",
    );

    // Deep links target each setting directly.
    await fireEvent.click(getByRole("button", { name: "Equalizer settings" }));
    expect(openSettingsSpy).toHaveBeenCalledWith("equalizer", "loudness");

    await fireEvent.click(getByRole("button", { name: "General settings" }));
    expect(openSettingsSpy).toHaveBeenCalledWith("general", "detect-tempo-key");

    await fireEvent.click(getByRole("button", { name: "Scanning settings" }));
    expect(openSettingsSpy).toHaveBeenCalledWith("sources", "background-sync-key");
    expect(await findByRole("dialog", { name: /Scanning/i })).toBeInTheDocument();

    loudnessStore.enabled = false;
    loudnessStore.analysisRemaining = 0;
    loudnessStore.analysisTotal = 0;
    prefs.detectTempoAndKey = false;
    musicalAnalysisStore.remaining = 0;
    musicalAnalysisStore.total = 0;
    prefs.backgroundSyncKeyHashing = false;
    syncKeyHashStore.remaining = 0;
    syncKeyHashStore.total = 0;
  });
});

describe("SettingsSources.svelte - folder suggestions toggle", () => {
  const LABEL = "Suggest folders to add to the library";

  beforeEach(() => {
    vi.clearAllMocks();
  });

  function mockHidden(hidden: boolean) {
    const base = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation((cmd: string, args?: unknown) =>
      cmd === "get_library_folder_suggestions_hidden"
        ? Promise.resolve(hidden)
        : base(cmd, args as never),
    );
    return base;
  }

  it("reflects the hidden state and asks the backend to turn suggestions back on", async () => {
    const base = mockHidden(true);
    const { findByLabelText } = await renderScanningSettings();
    const toggle = await findByLabelText(LABEL);
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).toHaveAttribute("aria-checked", "false");

    await fireEvent.click(toggle);
    expect(invoke).toHaveBeenCalledWith("set_library_folder_suggestions_hidden", {
      hidden: false,
    });
    // Nothing is assumed after the write: the row waits for the backend event.
    expect(toggle).toHaveAttribute("aria-checked", "false");

    mockHidden(false);
    const callback = vi
      .mocked(listen)
      .mock.calls.filter(([event]) => event === "library-folder-suggestions-changed")
      .at(-1)![1];
    callback({ payload: null } as never);
    await waitFor(() => expect(toggle).toHaveAttribute("aria-checked", "true"));
    vi.mocked(invoke).mockImplementation(base);
  });

  it("turns suggestions off from the toggle", async () => {
    const base = mockHidden(false);
    const { findByLabelText } = await renderScanningSettings();
    const toggle = await findByLabelText(LABEL);
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).toHaveAttribute("aria-checked", "true");

    await fireEvent.click(toggle);
    expect(invoke).toHaveBeenCalledWith("set_library_folder_suggestions_hidden", {
      hidden: true,
    });
    vi.mocked(invoke).mockImplementation(base);
  });

  it("resets ignored folders without touching the on/off state", async () => {
    const base = mockHidden(false);
    const { findByLabelText, findByRole } = await renderScanningSettings();
    await waitFor(async () => expect(await findByLabelText(LABEL)).toBeEnabled());

    await fireEvent.click(await findByRole("button", { name: "Reset ignored folders" }));

    expect(invoke).toHaveBeenCalledWith("reset_library_folder_suggestion_dismissals");
    expect(invoke).not.toHaveBeenCalledWith(
      "set_library_folder_suggestions_hidden",
      expect.anything(),
    );
    vi.mocked(invoke).mockImplementation(base);
  });
});

describe("SettingsSources.svelte - Scanning card", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("keeps the toggles off the page until the card is opened", async () => {
    const utils = render(SettingsSources);
    await utils.findByRole("button", { name: "Scanning settings…" });
    expect(utils.queryByLabelText("Real-time folder watching")).not.toBeInTheDocument();

    await openCard(utils, "Scanning");

    expect(await utils.findByLabelText("Real-time folder watching")).toBeInTheDocument();
    expect(utils.getByLabelText("Rescan library on startup")).toBeInTheDocument();
  });

  it("runs the scan buttons without opening the settings modal", async () => {
    const { collectionStore } = await import("../stores/collection.svelte");
    const startScan = vi.spyOn(collectionStore, "startScan").mockResolvedValue(undefined as never);
    const utils = render(SettingsSources);

    await fireEvent.click(await utils.findByRole("button", { name: /Rescan library/ }));

    expect(startScan).toHaveBeenCalledWith(false);
    expect(utils.queryByLabelText("Real-time folder watching")).not.toBeInTheDocument();
  });
});
