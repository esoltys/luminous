import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { updateModalStore, DEFAULT_RELEASE_NOTES_URL } from "./updateModal.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

describe("updateModalStore", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    updateModalStore.dismiss();
    updateModalStore.version = "";
    updateModalStore.bullets = [];
    updateModalStore.releaseUrl = DEFAULT_RELEASE_NOTES_URL;
  });

  it("fetches release highlights and opens the modal", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({
      version: "2026.12.1",
      bullets: ["Added What's New modal", "Improved startup speed"],
      release_url: "https://github.com/esoltys/luminous/releases",
    });

    await updateModalStore.showForVersion("2026.12.1", "fr-FR");

    expect(invoke).toHaveBeenCalledWith("fetch_release_highlights", {
      version: "2026.12.1",
      locale: "fr-FR",
    });
    expect(updateModalStore.isOpen).toBe(true);
    expect(updateModalStore.version).toBe("2026.12.1");
    expect(updateModalStore.bullets).toEqual(["Added What's New modal", "Improved startup speed"]);
    expect(updateModalStore.releaseUrl).toBe("https://github.com/esoltys/luminous/releases");
  });

  it("opens with empty bullets when invoke fails", async () => {
    vi.mocked(invoke).mockRejectedValueOnce(new Error("offline"));

    await updateModalStore.showForVersion("2026.12.1");

    expect(updateModalStore.isOpen).toBe(true);
    expect(updateModalStore.version).toBe("2026.12.1");
    expect(updateModalStore.bullets).toEqual([]);
    expect(updateModalStore.releaseUrl).toBe(DEFAULT_RELEASE_NOTES_URL);
  });

  it("does nothing when version is empty", async () => {
    await updateModalStore.showForVersion("");

    expect(invoke).not.toHaveBeenCalled();
    expect(updateModalStore.isOpen).toBe(false);
  });

  it("closes when dismiss() is called", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({
      version: "2026.12.1",
      bullets: [],
      release_url: DEFAULT_RELEASE_NOTES_URL,
    });

    await updateModalStore.showForVersion("2026.12.1");
    expect(updateModalStore.isOpen).toBe(true);

    updateModalStore.dismiss();
    expect(updateModalStore.isOpen).toBe(false);
  });
});
