import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { flushSync } from "svelte";
import SettingsAbout from "./SettingsAbout.svelte";
import { i18n } from "../stores/i18n.svelte";
import { updaterStore } from "../stores/updater.svelte";
import { openExternalUrl } from "../utils/openExternalUrl";
import { reportProblem } from "../utils/reportProblem";

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: vi.fn(),
}));

vi.mock("../utils/reportProblem", () => ({ reportProblem: vi.fn() }));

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

  it("replaces the old support card with the landing page's support block", () => {
    const { getByRole, queryByText } = render(SettingsAbout);

    expect(getByRole("heading", { name: 'Remember "Shareware"?' })).toBeInTheDocument();
    expect(queryByText(/consider supporting development/)).toBeNull();
  });

  it("shows the Store add-ons sentence once the install format is known and is not the Store", async () => {
    updaterStore.installFormatDetected = true;
    updaterStore.installFormat = {
      format: "windows_setup",
      human_name: "",
      supports_self_update: true,
    };
    const { getByText } = render(SettingsAbout);
    expect(getByText(/The Microsoft Store version of Luminous also offers/)).toBeInTheDocument();
  });

  it("leaves the Store add-ons sentence out of the Store build itself", () => {
    updaterStore.installFormatDetected = true;
    updaterStore.installFormat = { format: "msix", human_name: "", supports_self_update: false };
    const { queryByText } = render(SettingsAbout);
    expect(queryByText(/The Microsoft Store version of Luminous/)).toBeNull();
  });

  it("holds the Store add-ons sentence back until the install format has been detected", () => {
    updaterStore.installFormatDetected = false;
    const { queryByText } = render(SettingsAbout);
    expect(queryByText(/The Microsoft Store version of Luminous/)).toBeNull();
  });

  it("reports a problem through the same flow as Help", async () => {
    const { getByRole } = render(SettingsAbout);
    await fireEvent.click(getByRole("button", { name: /Report a problem/ }));
    expect(reportProblem).toHaveBeenCalledOnce();
  });

  it("renders the updated personal home tagline", () => {
    const { getByText } = render(SettingsAbout);
    expect(getByText("Your personal home for the music you already own.")).toBeInTheDocument();
  });

  it("renders the Application & Updates card above the external links grid", async () => {
    const { findByRole, getByRole } = render(SettingsAbout);
    const checkUpdatesBtn = await findByRole("button", { name: "Check for updates" });
    const homepageBtn = getByRole("button", { name: /Luminous homepage/ });

    expect(
      checkUpdatesBtn.compareDocumentPosition(homepageBtn) & Node.DOCUMENT_POSITION_FOLLOWING,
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
});
