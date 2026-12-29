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
    updateModalStore.hero = null;
    updateModalStore.sections = [];
    updateModalStore.releaseUrl = DEFAULT_RELEASE_NOTES_URL;
  });

  it("fetches release highlights and opens the modal", async () => {
    const hero = {
      url: "https://esoltys.dev/luminous/updates/2026.12.1.fr-FR.png",
      alt: "Nouveautés",
    };
    const sections = [
      { release: null, heading: "Microsoft Store:", bullets: ["Holiday Themes"] },
      {
        release: null,
        heading: "All Versions:",
        bullets: ["Added What's New modal", "Improved startup speed"],
      },
    ];
    vi.mocked(invoke).mockResolvedValueOnce({
      version: "2026.12.1",
      hero,
      sections,
      release_url: "https://github.com/esoltys/luminous/releases",
    });

    await updateModalStore.showForVersion("2026.12.1", "fr-FR");

    expect(invoke).toHaveBeenCalledWith("fetch_release_highlights", {
      version: "2026.12.1",
      locale: "fr-FR",
    });
    expect(updateModalStore.isOpen).toBe(true);
    expect(updateModalStore.version).toBe("2026.12.1");
    expect(updateModalStore.hero).toEqual(hero);
    expect(updateModalStore.sections).toEqual(sections);
    expect(updateModalStore.releaseUrl).toBe("https://github.com/esoltys/luminous/releases");
  });

  it("opens with empty sections when invoke fails", async () => {
    vi.mocked(invoke).mockRejectedValueOnce(new Error("offline"));

    await updateModalStore.showForVersion("2026.12.1");

    expect(updateModalStore.isOpen).toBe(true);
    expect(updateModalStore.version).toBe("2026.12.1");
    expect(updateModalStore.hero).toBeNull();
    expect(updateModalStore.sections).toEqual([]);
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
      sections: [],
      release_url: DEFAULT_RELEASE_NOTES_URL,
    });

    await updateModalStore.showForVersion("2026.12.1");
    expect(updateModalStore.isOpen).toBe(true);

    updateModalStore.dismiss();
    expect(updateModalStore.isOpen).toBe(false);
  });
});
