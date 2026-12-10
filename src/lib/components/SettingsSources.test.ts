import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { confirm } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { prefs } from "../stores/prefs.svelte";
import SettingsSources from "./SettingsSources.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => {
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
    return Promise.resolve(null);
  }),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn().mockResolvedValue(null),
  confirm: vi.fn(),
}));

describe("SettingsSources.svelte - WebDAV section", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders the WebDAV remote libraries card and configured server", async () => {
    const { findByText } = render(SettingsSources);

    expect(await findByText("Remote WebDAV")).toBeInTheDocument();
    expect(
      await findByText("https://cloud.example.com/remote.php/webdav/Music"),
    ).toBeInTheDocument();
  });

  it("no longer offers tempo detection, which moved to General with the BPM auto-playlists (#2131)", async () => {
    const { findByText, queryByText } = render(SettingsSources);

    await findByText("Remote WebDAV");
    expect(queryByText("Detect tempo and key")).toBeNull();
  });

  it("opens WebDavModal when clicking Add WebDAV", async () => {
    const { findByText, getByRole } = render(SettingsSources);

    const addBtn = await findByText("Add WebDAV…");
    await fireEvent.click(addBtn);

    expect(await findByText("Server URL")).toBeInTheDocument();
    expect(await findByText("Test Connection")).toBeInTheDocument();
  });
});

describe("SettingsSources.svelte - Media servers section", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("lists configured OpenSubsonic servers with their type and a disconnected status", async () => {
    const { findByText } = render(SettingsSources);

    expect(await findByText("Media servers")).toBeInTheDocument();
    expect(await findByText("https://music.example.com · navidrome 0.53.3")).toBeInTheDocument();
    expect(await findByText("Disconnected (Server unreachable?)")).toBeInTheDocument();
  });

  it("syncs a server and reports the stats", async () => {
    const { findByTestId, findByText } = render(SettingsSources);

    const row = await findByTestId("subsonic-server-row");
    await fireEvent.click(row.querySelector('button[aria-label="Sync Now"]')!);

    expect(invoke).toHaveBeenCalledWith("sync_subsonic_server", { id: 7 });
    expect(
      await findByText("Home Navidrome: 3 added, 1 updated, 0 removed, 0 errors"),
    ).toBeInTheDocument();
  });

  it("removes a server only after confirmation", async () => {
    vi.mocked(confirm).mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    const { findByTestId } = render(SettingsSources);

    const row = await findByTestId("subsonic-server-row");
    const removeBtn = row.querySelector('button[aria-label="Remove media server"]')!;

    await fireEvent.click(removeBtn);
    await waitFor(() => expect(confirm).toHaveBeenCalledTimes(1));
    expect(invoke).not.toHaveBeenCalledWith("delete_subsonic_server", expect.anything());

    await fireEvent.click(removeBtn);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_subsonic_server", { id: 7 }));
  });

  it("opens SubsonicModal when clicking Add Server", async () => {
    const { findByText } = render(SettingsSources);

    await fireEvent.click(await findByText("Add Server…"));

    expect(await findByText("Report Plays")).toBeInTheDocument();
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
    const { findByLabelText, findByRole } = render(SettingsSources);

    const select = (await findByLabelText("Default Library")) as HTMLSelectElement;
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
    const { findByLabelText } = render(SettingsSources);
    const toggle = await findByLabelText("Save artwork next to your music");
    expect(toggle).toBeInTheDocument();
  });

  it("opens confirmation dialog when toggling on and triggers sweep when confirmed", async () => {
    const { findByLabelText, findByText, queryByText } = render(SettingsSources);
    const toggle = await findByLabelText("Save artwork next to your music");
    expect(toggle).toBeInTheDocument();

    await fireEvent.click(toggle);

    // Modal should be visible
    expect(await findByText("Export artwork to music folders")).toBeInTheDocument();
    expect(await findByText("Export Artwork")).toBeInTheDocument();

    // Confirm
    const confirmBtn = await findByText("Export Artwork");
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(queryByText("Export artwork to music folders")).not.toBeInTheDocument();
    });
    expect(invoke).toHaveBeenCalledWith("sweep_artwork_to_folders");
  });

  it("closes confirmation dialog without enabling when cancelled", async () => {
    const { findByLabelText, findByText, queryByText } = render(SettingsSources);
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

    const { findByLabelText, findByText, queryByText, findAllByText } = render(SettingsSources);
    const toggle = await findByLabelText("Auto-Organize New Files & Tag Updates");

    // Click toggle to enable
    await fireEvent.click(toggle);

    // Confirmation dialog appears
    const dialogElements = await findAllByText("Enable Auto-Organize");
    expect(dialogElements.length).toBeGreaterThanOrEqual(1);
    expect(setAutoOrganizeSpy).not.toHaveBeenCalled();

    // Cancel
    const cancelBtn = await findByText("Cancel");
    await fireEvent.click(cancelBtn);

    await waitFor(() => {
      expect(queryByText("Enable Auto-Organize")).not.toBeInTheDocument();
    });
    expect(setAutoOrganizeSpy).not.toHaveBeenCalled();
  });

  it("enables Auto-Organize when confirmed in dialog", async () => {
    const { organizeStore } = await import("../stores/organizer.svelte");
    const setAutoOrganizeSpy = vi.spyOn(organizeStore, "setAutoOrganize");

    const { findByLabelText, findByText, queryByText, findAllByText } = render(SettingsSources);
    const toggle = await findByLabelText("Auto-Organize New Files & Tag Updates");

    await fireEvent.click(toggle);

    // Look for confirm button in dialog
    const confirmBtns = await findAllByText("Enable Auto-Organize");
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

  it("opens the Blocked Online Metadata modal when clicking Manage Blocklist", async () => {
    const { findByText } = render(SettingsSources);

    const manageBtn = await findByText("Manage Blocklist…");
    await fireEvent.click(manageBtn);

    expect(await findByText("No blocked metadata matches.")).toBeInTheDocument();
  });

  it("toggles background audio integrity and provenance verification", async () => {
    const { prefs } = await import("../stores/prefs.svelte");
    const spy = vi.spyOn(prefs, "setVerifyAudioIntegrityAndProvenance");

    const { findByLabelText } = render(SettingsSources);
    const toggle = await findByLabelText(
      "Verify audio integrity and lossless provenance in the background",
    );

    expect(toggle).toHaveAttribute("aria-checked", "false");
    await fireEvent.click(toggle);
    expect(spy).toHaveBeenCalledWith(true);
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
    const { findByLabelText } = render(SettingsSources);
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
    const { findByLabelText } = render(SettingsSources);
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
    const { findByLabelText, findByRole } = render(SettingsSources);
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
