import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import CoverDropConfirmModal from "./CoverDropConfirmModal.svelte";
import { openerStore } from "../stores/opener.svelte";

const drop = { target: { kind: "artist", key: "Muse" } as const, label: "Muse" };

describe("CoverDropConfirmModal.svelte", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockClear();
  });

  afterEach(() => {
    openerStore.pendingCoverDrop = null;
  });

  it("renders nothing until an image has been dropped", () => {
    const { queryByRole } = render(CoverDropConfirmModal);
    expect(queryByRole("dialog")).toBeNull();
  });

  it("names the target and starts on Cancel so Enter can't confirm by accident", async () => {
    openerStore.pendingCoverDrop = { drop, path: "C:/art/muse.jpg", hasCustom: false };
    const { getByText, getByTestId } = render(CoverDropConfirmModal);

    expect(getByText("Set cover art?")).toBeInTheDocument();
    expect(getByText(/for Muse\?/)).toBeInTheDocument();
    expect(getByTestId("cover-drop-preview")).toBeInTheDocument();
    await waitFor(() => expect(document.activeElement).toBe(getByText("Cancel").closest("button")));
  });

  it("offers to replace when custom art exists", () => {
    openerStore.pendingCoverDrop = { drop, path: "C:/art/muse.jpg", hasCustom: true };
    const { getByText } = render(CoverDropConfirmModal);
    expect(getByText("Replace cover art?")).toBeInTheDocument();
    expect(getByText("Replace")).toBeInTheDocument();
  });

  it("writes nothing on Cancel", async () => {
    openerStore.pendingCoverDrop = { drop, path: "C:/art/muse.jpg", hasCustom: false };
    const { getByText } = render(CoverDropConfirmModal);
    await fireEvent.click(getByText("Cancel"));
    expect(openerStore.pendingCoverDrop).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("set_custom_cover_art", expect.anything());
  });

  it("sets the cover on confirm", async () => {
    openerStore.pendingCoverDrop = { drop, path: "C:/art/muse.jpg", hasCustom: false };
    const { getByText } = render(CoverDropConfirmModal);
    await fireEvent.click(getByText("Use image"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("set_custom_cover_art", {
        target: drop.target,
        filePath: "C:/art/muse.jpg",
      }),
    );
  });
});
