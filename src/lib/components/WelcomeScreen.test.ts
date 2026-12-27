import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import WelcomeScreen from "./WelcomeScreen.svelte";
import { i18n } from "../stores/i18n.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { openerStore } from "../stores/opener.svelte";

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: vi.fn(),
}));

/** What the backend's Music folder check answers for the next render. */
function musicFolderIs(folder: string | null) {
  vi.mocked(invoke).mockImplementation(async (cmd) => {
    if (cmd === "quick_start_folder") return folder;
    return null;
  });
}

const button = (key: string) => screen.getByRole("button", { name: i18n.t(key) });

describe("WelcomeScreen.svelte", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    i18n.currentLocale = "en-CA";
    musicFolderIs(null);
  });

  it("offers Quick start for the Music folder and adds it in one click", async () => {
    musicFolderIs("C:\\Users\\Sam\\Music");
    const addDirectory = vi.spyOn(collectionStore, "addDirectory").mockResolvedValue();
    const onDone = vi.fn();
    render(WelcomeScreen, { onDone });

    await screen.findByRole("button", { name: i18n.t("welcome.quickStart") });
    expect(
      screen.getByText(i18n.t("welcome.quickStartFolder", { path: "C:\\Users\\Sam\\Music" })),
    ).toBeInTheDocument();
    await fireEvent.click(button("welcome.quickStart"));

    expect(addDirectory).toHaveBeenCalledWith("C:\\Users\\Sam\\Music");
    await waitFor(() => expect(onDone).toHaveBeenCalledOnce());
  });

  it("leaves Quick start out when there is no folder to offer", async () => {
    render(WelcomeScreen, { onDone: vi.fn() });

    await screen.findByRole("button", { name: i18n.t("welcome.choose") });
    expect(
      screen.queryByRole("button", { name: i18n.t("welcome.quickStart") }),
    ).not.toBeInTheDocument();
  });

  it.each([
    ["welcome.choose", () => vi.spyOn(collectionStore, "addDirectoryDialog")],
    ["welcome.files", () => vi.spyOn(openerStore, "openFileDialog")],
    ["welcome.folder", () => vi.spyOn(openerStore, "openFolderDialog")],
  ])("stays up after %s until something is chosen", async (key, spy) => {
    const picker = spy().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    const onDone = vi.fn();
    render(WelcomeScreen, { onDone });
    await screen.findByRole("button", { name: i18n.t(key) });

    await fireEvent.click(button(key));
    await waitFor(() => expect(button(key)).toBeEnabled());
    expect(onDone).not.toHaveBeenCalled();

    await fireEvent.click(button(key));
    await waitFor(() => expect(onDone).toHaveBeenCalledOnce());
    expect(picker).toHaveBeenCalledTimes(2);
  });

  it("opens the Terms of Service and Privacy Policy links externally", async () => {
    const { openExternalUrl } = await import("../utils/openExternalUrl");
    render(WelcomeScreen, { onDone: vi.fn() });

    await fireEvent.click(button("welcome.termsOfService"));
    expect(openExternalUrl).toHaveBeenCalledWith(
      "https://github.com/esoltys/luminous/blob/main/TERMS.md#english",
    );

    await fireEvent.click(button("welcome.privacyPolicy"));
    expect(openExternalUrl).toHaveBeenCalledWith(
      "https://github.com/esoltys/luminous/blob/main/PRIVACY.md#english",
    );
  });

  it("switches the screen and the legal links to the language picked on it", async () => {
    const { openExternalUrl } = await import("../utils/openExternalUrl");
    render(WelcomeScreen, { onDone: vi.fn() });

    await fireEvent.change(screen.getByRole("combobox", { name: i18n.t("welcome.language") }), {
      target: { value: "de" },
    });

    await waitFor(() => {
      expect(i18n.currentLocale).toBe("de");
    });
    await fireEvent.click(button("welcome.privacyPolicy"));
    expect(openExternalUrl).toHaveBeenLastCalledWith(
      "https://github.com/esoltys/luminous/blob/main/PRIVACY.md#deutsch",
    );
    i18n.currentLocale = "en-CA";
  });
});
