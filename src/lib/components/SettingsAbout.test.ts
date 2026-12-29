import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { flushSync } from "svelte";
import SettingsAbout from "./SettingsAbout.svelte";
import { i18n } from "../stores/i18n.svelte";
import { updaterStore, MICROSOFT_STORE_APP_URL } from "../stores/updater.svelte";
import { openExternalUrl } from "../utils/openExternalUrl";

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => {
    if (cmd === "get_commit_hash") {
      return Promise.resolve("048f421");
    }
    return Promise.resolve([]);
  }),
}));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn().mockResolvedValue("0.75.0"),
}));

describe("SettingsAbout.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    i18n.currentLocale = "en-CA";
    updaterStore.installFormatDetected = true;
    updaterStore.installFormat = { format: "unknown", human_name: "", supports_self_update: false };
  });

  it("leaves the support card to Supporting Luminous", () => {
    const { queryByRole } = render(SettingsAbout);
    expect(queryByRole("heading", { name: "Supporting Luminous" })).toBeNull();
  });

  it("leaves the links that are on Help to Help", () => {
    const { queryByRole } = render(SettingsAbout);
    const moved =
      /Luminous homepage|Reddit community|GitHub repository|Report a problem|Send feedback/;
    expect(queryByRole("button", { name: moved })).toBeNull();
  });

  it("leaves the About header, influences, and dedication out of Settings About", () => {
    const { queryByText, queryByRole } = render(SettingsAbout);
    expect(queryByRole("heading", { name: /Luminous Music Player/ })).toBeNull();
    expect(queryByText("Your personal home for the music you already own.")).toBeNull();
    expect(queryByText("Influences & acknowledgments")).toBeNull();
    expect(queryByText(/to My Girls/)).toBeNull();
  });

  it("renders the Application & Updates card above the credits and licence cards", async () => {
    const { findByRole, getByRole } = render(SettingsAbout);
    const checkUpdatesBtn = await findByRole("button", { name: "Check for updates" });
    const creditsBtn = getByRole("button", { name: "Credits & dependencies" });

    expect(
      checkUpdatesBtn.compareDocumentPosition(creditsBtn) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it("renders the version number and build commit hash", async () => {
    const { findByText } = render(SettingsAbout);
    expect(await findByText(/v0\.75\.0/)).toBeInTheDocument();
    expect(await findByText(/build 048f421/)).toBeInTheDocument();
  });

  it("pops the up-to-date check after a manual Check for Updates (#1239)", async () => {
    vi.spyOn(updaterStore, "checkForUpdates").mockImplementation(async () => {
      updaterStore.checkStatus = "up-to-date";
    });
    updaterStore.checkStatus = "idle";
    const { findByRole, container } = render(SettingsAbout);

    await fireEvent.click(await findByRole("button", { name: "Check for updates" }));

    await vi.waitFor(() => expect(container.querySelector(".anim-check-pop")).not.toBeNull());
  });

  it("does not pop the check when a background check comes back up-to-date (#1239)", async () => {
    updaterStore.checkStatus = "idle";
    const { findByText, container } = render(SettingsAbout);
    await findByText(/v0\.75\.0/);

    updaterStore.checkStatus = "checking";
    flushSync();
    updaterStore.checkStatus = "up-to-date";
    flushSync();

    expect(container.querySelector(".anim-check-pop")).toBeNull();
  });

  it("shows only What's new in the non-Store footer without Release notes", async () => {
    const { findByRole, queryByRole } = render(SettingsAbout);
    expect(await findByRole("button", { name: "What's new…" })).toBeInTheDocument();
    expect(queryByRole("button", { name: "Release notes" })).toBeNull();
  });

  it("renders the Store review prompt, View in Store button, and automatic-updates footer", async () => {
    updaterStore.installFormat = {
      format: "msix",
      human_name: "Microsoft Store",
      supports_self_update: false,
    };
    const { findByRole, getByText, queryByRole } = render(SettingsAbout);
    const storeBtn = await findByRole("button", { name: "View in Store" });
    expect(
      getByText("Enjoying Luminous? Leaving a review helps others find it."),
    ).toBeInTheDocument();
    const footerText = getByText("Updates are installed automatically.");
    const whatsNewBtn = await findByRole("button", { name: "What's new…" });
    expect(footerText.parentElement).toContainElement(whatsNewBtn);
    expect(queryByRole("button", { name: "Release notes" })).toBeNull();

    await fireEvent.click(storeBtn);
    expect(openExternalUrl).toHaveBeenCalledWith(MICROSOFT_STORE_APP_URL);
  });
});
