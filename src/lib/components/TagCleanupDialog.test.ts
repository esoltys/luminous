import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import TagCleanupDialog from "./TagCleanupDialog.svelte";
import { invoke } from "@tauri-apps/api/core";
import { tagCleanupStore } from "../stores/tagCleanup.svelte";
import type { TagCleanupPreview } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

const preview: TagCleanupPreview = {
  songs: [
    {
      song_id: 7,
      title: "Airbag",
      artist: "Radiohead",
      fields: [
        { kind: "promo_comment", value: "Downloaded from www.freemp3s.ru" },
        { kind: "encoder", value: "LAME 3.99r" },
      ],
    },
  ],
  skipped: 2,
};

describe("TagCleanupDialog.svelte", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    // Like the real invoke, always return a promise (the unmount cleanup chains on it).
    vi.mocked(invoke).mockResolvedValue(undefined);
    tagCleanupStore.checking = false;
    tagCleanupStore.preview = null;
    tagCleanupStore.error = null;
    tagCleanupStore.progress = null;
    tagCleanupStore.reviewOpen = false;
  });

  it("lists each removable field with its value, ticked by default", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(preview);
    const { getByText, getAllByRole } = render(TagCleanupDialog, {
      songIds: [7],
      onClose: vi.fn(),
    });

    await waitFor(() => expect(getByText("LAME 3.99r")).toBeInTheDocument());
    expect(invoke).toHaveBeenCalledWith("preview_tag_cleanup", { songIds: [7] });
    expect(getByText("Downloaded from www.freemp3s.ru")).toBeInTheDocument();
    const boxes = getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes).toHaveLength(2);
    expect(boxes.every((b) => b.checked)).toBe(true);
    expect(getByText(/couldn't be checked/)).toHaveTextContent("2");
  });

  it("sends only the fields still ticked", async () => {
    const onClose = vi.fn();
    vi.mocked(invoke)
      .mockResolvedValueOnce(preview)
      .mockResolvedValueOnce({ cleaned_songs: 1, removed_fields: 1, errors: [] });
    const { getByText, getAllByRole } = render(TagCleanupDialog, { songIds: [7], onClose });

    await waitFor(() => expect(getByText("LAME 3.99r")).toBeInTheDocument());
    await fireEvent.click(getAllByRole("checkbox")[1]);
    await fireEvent.click(getByText("Remove Selected"));

    expect(onClose).toHaveBeenCalled();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("apply_tag_cleanup", {
        selections: [{ song_id: 7, fields: [preview.songs[0].fields[0]] }],
      }),
    );
  });

  it("disables removal when everything is unticked", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(preview);
    const { getByText, getAllByRole } = render(TagCleanupDialog, {
      songIds: [7],
      onClose: vi.fn(),
    });

    await waitFor(() => expect(getByText("LAME 3.99r")).toBeInTheDocument());
    for (const box of getAllByRole("checkbox")) await fireEvent.click(box);
    expect(getByText("Remove Selected").closest("button")).toBeDisabled();
  });

  it("groups identical values across tracks and removes them from every track", async () => {
    const onClose = vi.fn();
    vi.mocked(invoke)
      .mockResolvedValueOnce({
        songs: [1, 2, 3].map((id) => ({
          song_id: id,
          title: `Song ${id}`,
          artist: "",
          fields: [
            { kind: "encoded_by", value: "P.M.I.A" },
            { kind: "id3v1_duplicate", value: `Artist – Song ${id}` },
          ],
        })),
        skipped: 0,
      })
      .mockResolvedValueOnce({ cleaned_songs: 3, removed_fields: 3, errors: [] });
    const { getByText, getAllByRole, queryByText } = render(TagCleanupDialog, {
      songIds: [1, 2, 3],
      onClose,
    });

    await waitFor(() => expect(getByText("P.M.I.A")).toBeInTheDocument());
    expect(getAllByRole("checkbox")).toHaveLength(2);
    expect(getAllByRole("checkbox")[0].closest("label")).toHaveTextContent("×3");
    // Per-track ID3v1 summaries collapse into one explained row.
    expect(queryByText("Artist – Song 1")).not.toBeInTheDocument();

    await fireEvent.click(getAllByRole("checkbox")[1]);
    await fireEvent.click(getByText("Remove Selected"));
    expect(onClose).toHaveBeenCalled();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("apply_tag_cleanup", {
        selections: [1, 2, 3].map((id) => ({
          song_id: id,
          fields: [{ kind: "encoded_by", value: "P.M.I.A" }],
        })),
      }),
    );
  });

  it("lists rip group signatures in their own section after encoded-by", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({
      songs: [
        {
          song_id: 1,
          title: "Song",
          artist: "",
          fields: [
            { kind: "rip_signature", value: "PMEDIA" },
            { kind: "encoded_by", value: "P.M.E.D.I.A" },
          ],
        },
      ],
      skipped: 0,
    });
    const { getByText } = render(TagCleanupDialog, { songIds: [1], onClose: vi.fn() });

    await waitFor(() => expect(getByText("Rip group signature")).toBeInTheDocument());
    expect(getByText("PMEDIA")).toBeInTheDocument();
    expect(
      getByText("Encoded by").compareDocumentPosition(getByText("Rip group signature")) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it("shows a description and waits for confirmation before checking the library", async () => {
    vi.mocked(invoke).mockReturnValueOnce(new Promise(() => {}));
    tagCleanupStore.open();
    const onClose = vi.fn();
    const { getByText } = render(TagCleanupDialog, { songIds: [], onClose });

    expect(getByText(/Scan your library in the background/)).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalled();

    await fireEvent.click(getByText("Check Tags"));
    expect(tagCleanupStore.reviewOpen).toBe(false);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("preview_tag_cleanup", { songIds: [] }),
    );
  });

  it("offers to run a library check in the background or cancel it", async () => {
    vi.mocked(invoke).mockReturnValueOnce(new Promise(() => {}));
    tagCleanupStore.startInBackground();
    tagCleanupStore.open();
    const onClose = vi.fn();
    const { getByText } = render(TagCleanupDialog, { songIds: [], onClose });

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("preview_tag_cleanup", { songIds: [] }),
    );
    await fireEvent.click(getByText("Run in Background"));
    expect(onClose).toHaveBeenCalled();
    await fireEvent.click(getByText("Cancel"));
    expect(invoke).toHaveBeenLastCalledWith("cancel_tag_cleanup");
  });

  it("says so when there is nothing to clean", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({ songs: [], skipped: 0 });
    const { getByText, queryByText } = render(TagCleanupDialog, { songIds: [7], onClose: vi.fn() });

    await waitFor(() => expect(getByText("No tag clutter found.")).toBeInTheDocument());
    expect(queryByText("Remove Selected")).not.toBeInTheDocument();
  });
});
