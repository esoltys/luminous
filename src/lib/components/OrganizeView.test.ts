import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, waitFor, fireEvent } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import { organizeStore } from "../stores/organizer.svelte";
import { toastStore } from "../stores/toast.svelte";
import OrganizeView from "./OrganizeView.svelte";
import { mockIpc } from "../testing/mockIpc";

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
      return Promise.resolve([]);
    }
    if (cmd === "get_curation_overview") {
      return Promise.resolve({
        unillustrated_albums: [],
        incomplete_albums: [],
        missing_core_tags_song_ids: [],
        suspected_provenance_songs: [],
        duplicate_groups: [],
      });
    }
    if (cmd === "apply_organize") {
      return Promise.resolve({
        moved_count: 0,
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

mockIpc((cmd: string) => defaultInvokeHandler(cmd));

describe("OrganizeView header status", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    vi.mocked(invoke).mockImplementation((cmd: string) => defaultInvokeHandler(cmd));
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    await organizeStore.init();
  });

  it("renders Organize heading and nothingToOrganize subtitle when ready and pending counts are both 0", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([]);
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByRole, findByText } = render(OrganizeView);

    expect(await findByRole("heading", { name: "Organize" })).toBeInTheDocument();
    expect(await findByText("Nothing to organize!")).toBeInTheDocument();
  });

  it("renders summaryWaitingOnCuration with broom icon when ready count is 0 and pending count > 0", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/track1.mp3",
            to_path: "/music/Rock/track1.mp3",
            status: "missing_tag",
            error_message: "Missing title",
            title: null,
            artist: "Artist",
            album: "Album",
            missing_fields: ["title"],
          },
        ]);
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText } = render(OrganizeView);

    await waitFor(async () => {
      expect(await findByText("1 song waiting on tags or review")).toBeInTheDocument();
    });
  });

  it("says it is loading, not a count, until the preview has reported", async () => {
    let finishPreview: (items: unknown[]) => void = () => {};
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return new Promise((resolve) => {
          finishPreview = resolve;
        });
      }
      if (cmd === "get_curation_overview") {
        return Promise.resolve({
          unillustrated_albums: [],
          incomplete_albums: [],
          missing_core_tags_song_ids: [9000],
          suspected_provenance_songs: [],
          duplicate_groups: [],
        });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText, queryByText } = render(OrganizeView);

    await waitFor(() => expect(invoke).toHaveBeenCalledWith("preview_organize", expect.anything()));
    expect(await findByText("Loading…")).toBeInTheDocument();
    expect(queryByText("1 song waiting on tags or review")).toBeNull();

    finishPreview([]);
    expect(await findByText("1 song waiting on tags or review")).toBeInTheDocument();
  });

  it("renders summaryReady with broom icon when ready count > 0", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/track1.mp3",
            to_path: "/music/Rock/track1.mp3",
            status: "ok",
            error_message: null,
            title: "Track 1",
            artist: "Artist",
            album: "Album",
            missing_fields: [],
          },
          {
            song_id: 2,
            from_path: "/music/track2.mp3",
            to_path: "/music/Rock/track2.mp3",
            status: "missing_tag",
            error_message: "Missing title",
            title: null,
            artist: "Artist",
            album: "Album",
            missing_fields: ["title"],
          },
        ]);
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText } = render(OrganizeView);

    await waitFor(async () => {
      expect(await findByText("1 unorganized song")).toBeInTheDocument();
    });
  });

  it("counts every song of a shelf album in the waiting header when nothing is ready to move", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([]);
      }
      if (cmd === "get_curation_overview") {
        return Promise.resolve({
          unillustrated_albums: [
            {
              album_key: "album-1",
              album: "Amnesiac",
              artist: "Radiohead",
              year: 2001,
              track_count: 11,
              disc_count: 1,
              art_embedded: false,
              art_automatic: null,
              art_manual: null,
              genre: "Art Rock",
              rating: -1,
              sample_song_id: 101,
              song_ids: [101, 102],
            },
          ],
          incomplete_albums: [],
          missing_core_tags_song_ids: [],
          suspected_provenance_songs: [],
          duplicate_groups: [],
        });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText } = render(OrganizeView);

    await waitFor(async () => {
      expect(await findByText("2 songs waiting on tags or review")).toBeInTheDocument();
    });
  });

  it("counts a duplicate's extra copy once, though the move list and shelf both report it", async () => {
    const copy = { id: 213696, title: "Back Home" };
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        // The copy's new name clashes with the original's.
        return Promise.resolve([
          {
            song_id: copy.id,
            from_path: "/music/Back Home - Copy/Back Home.mp3",
            to_path: "/music/Back Home/Back Home.mp3",
            status: "collision",
            error_message: null,
          },
        ]);
      }
      if (cmd === "get_duplicate_track_groups" || cmd === "get_curation_overview") {
        const groups = [
          {
            group_key: "back-home",
            title: "Back Home",
            artist: "Balcony Sunrise",
            album: "Back Home",
            candidates: [
              {
                song: { id: 149, title: "Back Home" },
                playlist_count: 0,
                tags: [],
                provenance: null,
              },
              { song: copy, playlist_count: 0, tags: [], provenance: null },
            ],
          },
        ];
        if (cmd === "get_duplicate_track_groups") return Promise.resolve(groups);
        return Promise.resolve({
          unillustrated_albums: [],
          incomplete_albums: [],
          missing_core_tags_song_ids: [],
          suspected_provenance_songs: [],
          duplicate_groups: groups,
          corrupt_songs: [],
          integrity_warnings: [],
        });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText } = render(OrganizeView);

    await waitFor(async () => {
      expect(await findByText("1 song waiting on tags or review")).toBeInTheDocument();
    });
  });

  it("adds the move list's held-back songs to the shelf's in the waiting header", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 1,
            from_path: "/music/track1.mp3",
            to_path: "/music/Rock/track1.mp3",
            status: "missing_tag",
            error_message: "Missing title",
            title: null,
            artist: "Artist",
            album: "Album",
            missing_fields: ["title"],
          },
        ]);
      }
      if (cmd === "get_curation_overview") {
        return Promise.resolve({
          unillustrated_albums: [],
          incomplete_albums: [],
          missing_core_tags_song_ids: [9000, 9001],
          suspected_provenance_songs: [],
          duplicate_groups: [],
        });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByText } = render(OrganizeView);

    await waitFor(async () => {
      expect(await findByText("3 songs waiting on tags or review")).toBeInTheDocument();
    });
  });

  it("exposes row actions via right-click context menu instead of inline row buttons", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "preview_organize") {
        return Promise.resolve([
          {
            song_id: 42,
            from_path: "/music/Artist/Track.mp3",
            to_path: "/music/Artist/Album/01 Track.mp3",
            status: "ok",
            error_message: null,
            title: "Track",
            artist: "Artist",
            album: "Album",
            missing_fields: [],
          },
        ]);
      }
      if (cmd === "locate_song_in_files") {
        return Promise.resolve({ root: "/music", path: "/music/Artist/Track.mp3" });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByRole, queryByRole, findByText } = render(OrganizeView);
    const row = await findByRole("row");

    expect(queryByRole("button", { name: "Edit tags…" })).toBeNull();

    await fireEvent.contextMenu(row);

    expect(await findByText("Edit tags…")).toBeInTheDocument();
    expect(await findByText("View in Files")).toBeInTheDocument();
  });

  it("opens the overflow menu with Clean Up Library and Clean Up Tags...", async () => {
    const { findByTitle, findByText, queryByText } = render(OrganizeView);

    expect(queryByText("Clean up library")).toBeNull();
    expect(queryByText("Clean up tags…")).toBeNull();

    const moreBtn = await findByTitle("More actions");
    await fireEvent.click(moreBtn);

    expect(await findByText("Clean up library")).toBeInTheDocument();
    expect(await findByText("Clean up tags…")).toBeInTheDocument();
  });

  it("shows a natural message when Clean Up Library finds nothing to clean", async () => {
    toastStore.messages = [];
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "prune_missing_songs") {
        return Promise.resolve({
          deleted_songs: 0,
          removed_folders: 0,
          merged_duplicates: 0,
        });
      }
      return defaultInvokeHandler(cmd);
    });

    const { findByTitle, findByText } = render(OrganizeView);
    const moreBtn = await findByTitle("More actions");
    await fireEvent.click(moreBtn);
    await fireEvent.click(await findByText("Clean up library"));

    await waitFor(() => {
      expect(toastStore.messages).toContainEqual(
        expect.objectContaining({
          text: "No missing songs, empty folders, or duplicates found.",
          variant: "info",
        }),
      );
    });
  });
});
