import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import CoverArtMenuItems from "./CoverArtMenuItems.svelte";
import { customCoversStore } from "../stores/customCovers.svelte";

const target = { kind: "album", album_key: "muse\u001fabsolution" } as const;

describe("CoverArtMenuItems.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.spyOn(customCoversStore, "chooseAndSet").mockResolvedValue();
    vi.spyOn(customCoversStore, "reset").mockResolvedValue();
  });

  it("offers Change but not Reset while no custom art is set", async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const { getByText, queryByText } = render(CoverArtMenuItems, {
      props: { target, onClose: vi.fn() },
    });
    expect(getByText("Change cover art…")).toBeInTheDocument();
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_custom_cover_art", { target }));
    expect(queryByText("Reset cover art")).toBeNull();
  });

  it("offers Reset once custom art is set, and closes the menu before acting", async () => {
    vi.mocked(invoke).mockResolvedValue("custom-abc.jpg");
    const onClose = vi.fn();
    const { findByText } = render(CoverArtMenuItems, { props: { target, onClose } });
    await fireEvent.click(await findByText("Reset cover art"));
    expect(onClose).toHaveBeenCalled();
    expect(customCoversStore.reset).toHaveBeenCalledWith(target);
  });

  it("opens the picker from Change", async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const onClose = vi.fn();
    const { getByText } = render(CoverArtMenuItems, { props: { target, onClose } });
    await fireEvent.click(getByText("Change cover art…"));
    expect(onClose).toHaveBeenCalled();
    expect(customCoversStore.chooseAndSet).toHaveBeenCalledWith(target);
  });

  it("passes the target it had when clicked, even if closing the menu takes it away", async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    let open = true;
    const props = {
      get target() {
        return open ? target : (undefined as unknown as typeof target);
      },
      onClose: () => {
        open = false;
      },
    };
    const { getByText } = render(CoverArtMenuItems, { props });
    await fireEvent.click(getByText("Change cover art…"));
    expect(customCoversStore.chooseAndSet).toHaveBeenCalledWith(target);
  });
});
