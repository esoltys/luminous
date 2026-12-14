import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { organizeStore } from "../stores/organizer.svelte";
import OrganizeFiles from "./OrganizeFiles.svelte";

vi.mock("svelte-virtual-list-ts", async () => {
  const mod = await import("./__mocks__/VirtualList.svelte");
  return { VirtualList: mod.default };
});

vi.mock("../utils/motion", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../utils/motion")>();
  return {
    ...actual,
    slide: (node: Element, params: any = {}) => actual.slide(node, { ...params, duration: 0 }),
  };
});

const { defaultInvokeHandler } = vi.hoisted(() => {
  const defaultInvokeHandler = (cmd: string) => {
    if (cmd === "get_organize_config") {
      return Promise.resolve({
        auto_organize: false,
        template: "%albumartist/{%year - }{%album/}{%disc-}{%track }%title",
        preset: "default",
        destination_mode: "original",
        custom_destination_dir: "",
        replace_spaces: false,
        ascii_only: false,
        clean_empty_dirs: true,
        move_extra_files: true,
      });
    }
    if (cmd === "preview_organize") {
      return Promise.resolve([
        {
          song_id: 1,
          from_path: "/music/a.mp3",
          to_path: "/music/Rock/a.mp3",
          status: "ok",
          error_message: null,
          title: "Track A",
          artist: "Artist A",
          album: "Album A",
          missing_fields: [],
        },
        {
          song_id: 2,
          from_path: "/music/b.mp3",
          to_path: "/music/Rock/b.mp3",
          status: "ok",
          error_message: null,
          title: "Track B",
          artist: "Artist B",
          album: "Album B",
          missing_fields: [],
        },
      ]);
    }
    if (cmd === "apply_organize") {
      return Promise.resolve({
        moved_count: 2,
        skipped_count: 0,
        errors: [],
      });
    }
    if (cmd === "set_organize_config") {
      return Promise.resolve(false);
    }
    return Promise.resolve(null);
  };
  return { defaultInvokeHandler };
});

const { listenCallbacks } = vi.hoisted(() => ({
  listenCallbacks: {} as Record<string, () => void>,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => defaultInvokeHandler(cmd)),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockImplementation((event: string, cb: () => void) => {
    listenCallbacks[event] = cb;
    return Promise.resolve(() => {});
  }),
}));

describe("OrganizeFiles safeguards", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    vi.mocked(invoke).mockImplementation((cmd: string) => defaultInvokeHandler(cmd));
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    await organizeStore.init();
  });

  it("does not apply immediately when applyRequestKey increments; opens confirmation modal with impact breakdown", async () => {
    const { findByText, findAllByText, queryByText, rerender } = render(OrganizeFiles, {
      songIds: [1, 2],
      applyRequestKey: 0,
    });

    // Wait for preview to settle
    await findByText("All (2)");
    await rerender({ songIds: [1, 2], applyRequestKey: 1 });

    // invoke("apply_organize") should NOT be called yet
    expect(invoke).not.toHaveBeenCalledWith("apply_organize", expect.anything());

    // Confirmation dialog should appear repeating consequences
    const dialogTitles = await findAllByText("Organize files");
    expect(dialogTitles.length).toBeGreaterThanOrEqual(1);

    expect(
      await findByText((content) =>
        content.includes("You are about to move 2 files into 1 folder."),
      ),
    ).toBeInTheDocument();

    expect(
      await findByText((content) => content.includes("Empty source folders will be deleted.")),
    ).toBeInTheDocument();

    expect(
      await findByText((content) =>
        content.includes("Companion files (artwork, lyrics, and cue sheets) will also be moved."),
      ),
    ).toBeInTheDocument();

    // Cancel closes dialog without applying
    const cancelBtns = await findAllByText("Cancel");
    const dialogCancelBtn = cancelBtns[cancelBtns.length - 1];
    await fireEvent.click(dialogCancelBtn);

    await waitFor(() => {
      expect(
        queryByText((content) => content.includes("You are about to move 2 files into 1 folder.")),
      ).not.toBeInTheDocument();
    });
    expect(invoke).not.toHaveBeenCalledWith("apply_organize", expect.anything());
  });

  it("executes apply_organize and persists confirmed config when confirmed in dialog", async () => {
    const updateConfigSpy = vi.spyOn(organizeStore, "updateConfig");

    const { findByText, findAllByText, rerender } = render(OrganizeFiles, {
      songIds: [1, 2],
      applyRequestKey: 0,
    });

    await findByText("All (2)");
    await rerender({ songIds: [1, 2], applyRequestKey: 1 });

    // Click confirm in dialog
    const confirmBtns = await findAllByText("Organize files");
    const confirmBtn = confirmBtns.find((el) => el.tagName === "BUTTON")!;
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("apply_organize", {
        items: [
          { song_id: 1, from_path: "/music/a.mp3", to_path: "/music/Rock/a.mp3" },
          { song_id: 2, from_path: "/music/b.mp3", to_path: "/music/Rock/b.mp3" },
        ],
        cleanEmptyDirs: true,
        moveExtraFiles: true,
      });
    });

    expect(updateConfigSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        clean_empty_dirs: true,
        move_extra_files: true,
      }),
    );
  });

  it("opens confirmation dialog when pressing Enter outside inputs/buttons", async () => {
    const { findByText, findAllByText } = render(OrganizeFiles, {
      songIds: [1, 2],
    });

    await findByText("All (2)");

    // Fire Enter on window/body
    await fireEvent.keyDown(window, { key: "Enter" });

    // Confirm dialog should be open
    const dialogTitles = await findAllByText("Organize files");
    expect(dialogTitles.length).toBeGreaterThanOrEqual(1);
    expect(
      await findByText((content) =>
        content.includes("You are about to move 2 files into 1 folder."),
      ),
    ).toBeInTheDocument();
  });

  it("describes presets as a folder/file outline instead of the raw pattern", async () => {
    const { findByRole } = render(OrganizeFiles, {
      songIds: [1],
    });

    await fireEvent.click(await findByRole("button", { name: "Naming & destination settings…" }));

    const defaultCard = await findByRole("button", { name: "Default" });
    expect(defaultCard).toHaveAccessibleDescription(
      "Folder: Album artist. Folder: Year - Album. File name: Track and title.",
    );

    const alternativeCard = await findByRole("button", { name: "Alternative" });
    expect(alternativeCard).toHaveAccessibleDescription(
      "Folder: Artist. Folder: Album (Year). Folder: Disc (multi-disc only). File name: Track, artist and title.",
    );

    // No pattern syntax anywhere on the preset cards.
    for (const card of [defaultCard, alternativeCard]) {
      expect(card.textContent).not.toContain("%");
    }
    // Custom isn't selected, so its pattern field isn't rendered either.
    expect(document.querySelector("#template-input")).toBeNull();
  });

  it("seeds the Custom field with the previously selected preset's pattern", async () => {
    const { findByRole } = render(OrganizeFiles, {
      songIds: [1],
    });

    await fireEvent.click(await findByRole("button", { name: "Naming & destination settings…" }));

    await fireEvent.click(await findByRole("button", { name: "Alternative" }));
    await fireEvent.click(await findByRole("button", { name: "Custom" }));

    await waitFor(() => {
      expect(document.querySelector<HTMLInputElement>("#template-input")?.value).toBe(
        "%artist/%album (%year)/{CD %disc/}{%track-}%artist-%title",
      );
    });
  });

  it("marks draft active without writing to SQLite when options change, and Revert restores store values", async () => {
    const setConfigSpy = vi.fn();
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "set_organize_config") {
        setConfigSpy();
        return Promise.resolve(false);
      }
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/a.mp3",
            to_path: "/music/Rock/a.mp3",
            status: "ok",
            error_message: null,
          },
        ]);
      }
      return Promise.resolve(null);
    });

    const { findByText, findByRole, queryByText } = render(OrganizeFiles, {
      songIds: [1],
    });

    await fireEvent.click(await findByRole("button", { name: "Naming & destination settings…" }));

    expect(organizeStore.isDraftActive).toBe(false);

    // Switch to Custom preset
    const customPresetBtn = await findByRole("button", { name: "Custom" });
    await fireEvent.click(customPresetBtn);

    // isDraftActive should now be true
    await waitFor(() => {
      expect(organizeStore.isDraftActive).toBe(true);
    });

    // Verify set_organize_config was NOT called
    expect(setConfigSpy).not.toHaveBeenCalled();

    // Revert button should be visible
    const revertBtn = await findByText("Revert");
    expect(revertBtn).toBeInTheDocument();

    // Clicking Revert restores store config
    await fireEvent.click(revertBtn);

    await waitFor(() => {
      expect(organizeStore.isDraftActive).toBe(false);
    });
    expect(queryByText("Revert")).not.toBeInTheDocument();
  });

  it("filters preview rows with interactive filter pills and hides zero-count pills", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/track1.mp3",
            to_path: "/music/Rock/track1.mp3",
            status: "ok",
            error_message: null,
            title: "Song Ready",
            artist: "Artist Alpha",
            album: "Album Alpha",
            missing_fields: [],
          },
          {
            song_id: 2,
            from_path: "/music/track2.mp3",
            to_path: "/music/Rock/track2.mp3",
            status: "missing_tag",
            error_message: "Missing title, artist",
            title: null,
            artist: null,
            album: "Album Alpha",
            missing_fields: ["title", "artist"],
          },
        ]);
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText, findAllByText, queryByText, findByRole } = render(OrganizeFiles, {
      songIds: [1, 2],
    });

    // Check filter pills
    expect(await findByText("All (2)")).toBeInTheDocument();
    expect(await findByText("Ready to move (1)")).toBeInTheDocument();
    expect(await findByText("Needs tags (1)")).toBeInTheDocument();

    // 0-count pills should not be rendered
    expect(queryByText(/Duplicate copies/)).not.toBeInTheDocument();
    expect(queryByText(/Errors/)).not.toBeInTheDocument();

    // Both songs displayed under "All"
    expect(await findByText("Song Ready")).toBeInTheDocument();
    expect(await findByText("track2")).toBeInTheDocument();
    expect(await findByText("Missing tag: Title, Artist")).toBeInTheDocument();

    // Context menu includes Edit Tags
    await fireEvent.contextMenu(await findByText("track2"));
    const editTagsOptions = await findAllByText("Edit tags…");
    expect(editTagsOptions.length).toBeGreaterThanOrEqual(1);

    // Filter by "Needs tags"
    const needsTagsBtn = await findByRole("button", { name: "Needs tags (1)" });
    await fireEvent.click(needsTagsBtn);

    await waitFor(() => {
      expect(queryByText("Song Ready")).not.toBeInTheDocument();
      expect(queryByText("track2")).toBeInTheDocument();
    });

    // Filter by "Ready to move"
    const readyBtn = await findByRole("button", { name: "Ready to move (1)" });
    await fireEvent.click(readyBtn);

    await waitFor(() => {
      expect(queryByText("Song Ready")).toBeInTheDocument();
      expect(queryByText("track2")).not.toBeInTheDocument();
    });
  });

  it("holds back untagged tracks by default and includes them when toggle is checked", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/track1.mp3",
            to_path: "/music/Rock/track1.mp3",
            status: "ok",
            error_message: null,
            title: "Song Ready",
            artist: "Artist Alpha",
            album: "Album Alpha",
            missing_fields: [],
          },
          {
            song_id: 2,
            from_path: "/music/track2.mp3",
            to_path: "/music/Unknown/track2.mp3",
            status: "missing_tag",
            error_message: "Missing title, artist",
            title: null,
            artist: null,
            album: null,
            missing_fields: ["title", "artist"],
          },
        ]);
      }
      if (cmd === "apply_organize") {
        return Promise.resolve({ moved_count: 1, skipped_count: 0, errors: [] });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText, findAllByText, findByLabelText, findByRole, rerender } = render(
      OrganizeFiles,
      {
        songIds: [1, 2],
        applyRequestKey: 0,
      },
    );

    await findByText("All (2)");
    await rerender({ songIds: [1, 2], applyRequestKey: 1 });

    // Default: only 1 file is about to move (un-tagged track held back)
    expect(
      await findByText((content) =>
        content.includes("You are about to move 1 file into 1 folder."),
      ),
    ).toBeInTheDocument();

    // Cancel dialog
    const cancelBtns = await findAllByText("Cancel");
    await fireEvent.click(cancelBtns[cancelBtns.length - 1]);

    // Turn on the "Include songs with missing tags" toggle
    const toggle = await findByLabelText("Include songs with missing tags");
    await fireEvent.click(toggle);

    // Trigger apply again
    await rerender({ songIds: [1, 2], applyRequestKey: 2 });

    // Now 2 files are included
    expect(
      await findByText((content) => content.includes("You are about to move 2 files")),
    ).toBeInTheDocument();

    // Confirm dialog applies both items
    const confirmBtns = await findAllByText("Organize files");
    const confirmBtn = confirmBtns.find((el) => el.tagName === "BUTTON")!;
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("apply_organize", {
        items: [
          { song_id: 1, from_path: "/music/track1.mp3", to_path: "/music/Rock/track1.mp3" },
          { song_id: 2, from_path: "/music/track2.mp3", to_path: "/music/Unknown/track2.mp3" },
        ],
        cleanEmptyDirs: true,
        moveExtraFiles: true,
      });
    });
  });

  it("opens template and destination settings in a detail modal from the overview card", async () => {
    const { findByText, queryByText, findByRole, queryByRole } = render(OrganizeFiles, {
      songIds: [],
    });

    // Overview card displays title, blurb, and active template · destination status
    const cardBtn = await findByRole("button", { name: "Naming & destination settings…" });
    const card = cardBtn.parentElement!;
    expect(card).toHaveTextContent("Naming & destination");
    expect(card).toHaveTextContent("Default · Same library");

    // Modal is closed by default
    expect(queryByRole("dialog")).not.toBeInTheDocument();
    expect(queryByText("Examples")).not.toBeInTheDocument();

    // Clicking the card opens SettingsDetailModal with template and destination controls
    await fireEvent.click(cardBtn);

    const dialog = await findByRole("dialog", { name: "Naming & destination" });
    expect(dialog).toBeInTheDocument();
    expect(await findByText("Template pattern")).toBeInTheDocument();
    expect(queryByText("Destination & options")).not.toBeInTheDocument();
    expect(await findByText("Move sidecar files")).toBeInTheDocument();
    expect(await findByText("Examples")).toBeInTheDocument();

    // Closing the modal returns to the overview card
    await fireEvent.click(await findByRole("button", { name: "Close" }));

    await waitFor(() => {
      expect(queryByRole("dialog")).not.toBeInTheDocument();
      expect(queryByText("Examples")).not.toBeInTheDocument();
    });
  });

  // A duplicate the Compare Duplicates card already lists doesn't earn the preview card;
  // a duplicate it doesn't list (a name clash) does.
  it.each([
    ["no file would move", "unchanged", [], false],
    ["the only rows are duplicates the shelf lists", "collision", [1], false],
    ["a duplicate row isn't in any duplicate group", "collision", [], true],
  ])("preview card when %s", async (_case, status, groupedSongIds, shown) => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_duplicate_track_groups") {
        return Promise.resolve(
          groupedSongIds.length > 0
            ? [{ candidates: groupedSongIds.map((id) => ({ song: { id } })) }]
            : [],
        );
      }
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/Artist/Album/01 Song.mp3",
            to_path: "/music/Artist/Album/01 Song (copy).mp3",
            status,
            error_message: null,
          },
        ]);
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText, findByRole, queryByRole } = render(OrganizeFiles, {
      songIds: [],
    });

    // The overview card renders, and the preview has had time to resolve.
    await findByRole("button", { name: "Naming & destination settings…" });
    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("preview_organize", expect.anything()),
    );
    if (shown) {
      expect(await findByRole("button", { name: "Refresh preview" })).toBeInTheDocument();
    } else {
      expect(queryByRole("button", { name: "Refresh preview" })).not.toBeInTheDocument();
    }
  });

  it("shows the preview card when files would move", async () => {
    const { findByRole } = render(OrganizeFiles, { songIds: [] });

    // defaultInvokeHandler's preview moves two files.
    expect(await findByRole("button", { name: "Refresh preview" })).toBeInTheDocument();
  });

  it("summarizes a preset by name and shows the raw pattern only for Custom", async () => {
    const { findByRole, queryByRole } = render(OrganizeFiles, {
      songIds: [],
    });

    const cardBtn = await findByRole("button", { name: "Naming & destination settings…" });
    const card = cardBtn.parentElement!;
    expect(card).toHaveTextContent("Default · Same library");
    expect(card.textContent).not.toContain("%");

    await fireEvent.click(cardBtn);
    await fireEvent.click(await findByRole("button", { name: "Custom" }));
    await fireEvent.click(await findByRole("button", { name: "Close" }));
    await waitFor(() => expect(queryByRole("dialog")).not.toBeInTheDocument());

    expect(card).toHaveTextContent(
      "%albumartist/{%year - }{%album/}{%disc-}{%track }%title · Same library",
    );
  });

  it("shows attention status when custom destination is selected without a folder", async () => {
    const { findByRole } = render(OrganizeFiles, {
      songIds: [],
    });

    const cardBtn = await findByRole("button", { name: "Naming & destination settings…" });
    const card = cardBtn.parentElement!;
    await fireEvent.click(cardBtn);
    await fireEvent.click(await findByRole("button", { name: "Custom…" }));

    expect(card).toHaveTextContent("Default · choose a destination folder");
    expect(card.querySelector('[data-status-kind="attention"]')).toBeInTheDocument();
  });

  it("refreshes preview when library-changed fires while open", async () => {
    render(OrganizeFiles, { songIds: [] });

    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("preview_organize", expect.anything()),
    );
    const initialCalls = vi
      .mocked(invoke)
      .mock.calls.filter(([cmd]) => cmd === "preview_organize").length;

    expect(listenCallbacks["library-changed"]).toBeDefined();
    listenCallbacks["library-changed"]();

    await waitFor(() => {
      const nextCalls = vi
        .mocked(invoke)
        .mock.calls.filter(([cmd]) => cmd === "preview_organize").length;
      expect(nextCalls).toBeGreaterThan(initialCalls);
    });
  });
});
