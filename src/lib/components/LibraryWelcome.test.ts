import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import LibraryWelcome from "./LibraryWelcome.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openExternalUrl } from "../utils/openExternalUrl";
import { mockIpc } from "../testing/mockIpc";

mockIpc(async (cmd: string) => {
  if (cmd === "get_supported_extensions") {
    return { audio: ["mp3", "flac"], playlists: ["m3u", "pls"] };
  }
  if (cmd === "open_and_play" || cmd === "add_paths_to_queue") return { played: 0, skipped: 0 };
});

vi.mock("../utils/openExternalUrl", () => ({ openExternalUrl: vi.fn() }));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
  save: vi.fn(),
}));

describe("LibraryWelcome.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.libraryLoaded = true;
    collectionStore.dbSchemaStatus = null;
  });

  // Before the first library read lands, an empty view is a large library
  // still loading, not a missing one (#1968).
  it("shows a loading state instead of offering a library before the first load", () => {
    collectionStore.libraryLoaded = false;
    render(LibraryWelcome);
    expect(screen.getByRole("status")).toHaveTextContent("Loading your library…");
    expect(screen.queryByRole("button", { name: /Add a folder/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /Open files/ })).toBeNull();
  });

  // A database a newer build changed incompatibly reads as empty, so it gets an
  // update prompt instead of "add a folder"; a merely newer one is compatible.
  it("asks the user to update when the library is blocked by a newer build", () => {
    collectionStore.dbSchemaStatus = { db_version: 130, app_version: 120, db_access: "blocked" };
    render(LibraryWelcome);
    expect(screen.getByText("Database from a newer version")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Add a folder/ })).toBeNull();
  });

  it("offers the normal welcome when the database is only read-only", () => {
    collectionStore.dbSchemaStatus = { db_version: 130, app_version: 120, db_access: "read_only" };
    render(LibraryWelcome);
    expect(screen.queryByText("Database from a newer version")).toBeNull();
    expect(screen.getByRole("button", { name: /Add a folder/ })).toBeInTheDocument();
  });

  it("offers adding a folder as primary alongside playing files without a library", () => {
    render(LibraryWelcome);
    expect(screen.getByRole("heading", { name: "Play your music" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Add a folder/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Open files/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Play a folder/ })).toBeInTheDocument();
  });

  it("plays a picked folder without adding it to the watched library", async () => {
    vi.mocked(open).mockResolvedValueOnce(["C:\\Music\\Album"]);
    render(LibraryWelcome);

    await fireEvent.click(screen.getByRole("button", { name: /Play a folder/ }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("open_and_play", { paths: ["C:\\Music\\Album"] });
    });
    expect(open).toHaveBeenCalledWith(expect.objectContaining({ directory: true, multiple: true }));
    expect(invoke).not.toHaveBeenCalledWith("add_directory", expect.anything());
    expect(invoke).not.toHaveBeenCalledWith("scan_directories", expect.anything());
  });

  it("opens the audio file picker from Open files", async () => {
    vi.mocked(open).mockResolvedValueOnce(null);
    render(LibraryWelcome);

    await fireEvent.click(screen.getByRole("button", { name: /Open files/ }));

    await waitFor(() => {
      expect(open).toHaveBeenCalledWith(
        expect.objectContaining({ directory: false, multiple: true }),
      );
    });
  });

  it("opens Getting started in the web guide from the guide link", async () => {
    render(LibraryWelcome);

    await fireEvent.click(screen.getByRole("button", { name: "User guide" }));

    expect(openExternalUrl).toHaveBeenCalledWith(
      "https://esoltys.dev/luminous/guide/en/#getting-started",
    );
  });
});
