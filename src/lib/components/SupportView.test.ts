import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import SupportView from "./SupportView.svelte";
import { ipcFixture } from "../testing/tauriFixtures";
import AddonsMovedNotice from "./AddonsMovedNotice.svelte";
import { addonsStore } from "../stores/addons.svelte";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { updaterStore } from "../stores/updater.svelte";
import { i18n } from "../stores/i18n.svelte";

let saved: Record<string, string> = {};

function install(format: string) {
  updaterStore.installFormatDetected = true;
  updaterStore.installFormat = { format, human_name: "", supports_self_update: false };
}

beforeEach(() => {
  vi.clearAllMocks();
  saved = {};
  appSettingsStore.resetForTest();
  vi.mocked(invoke).mockImplementation(async (cmd, args) =>
    cmd === "get_all_app_settings" ? saved : (ipcFixture(cmd, args as never) ?? null),
  );
  i18n.currentLocale = "en-CA";
  install("msix");
});

afterEach(() => {
  addonsStore.statuses = {};
});

describe("SupportView.svelte", () => {
  it("shows the About hero card with dedication (and no maple leaf) before the support card and add-ons", () => {
    addonsStore.applyEvent({ id: "mothman", state: "unowned" });
    const { getByRole, getByText, getByAltText } = render(SupportView);
    const about = getByRole("heading", { level: 1, name: /Luminous Music Player/ });
    const creator = getByRole("button", { name: "Eric Soltys" });
    const dedication = getByText("❤️ to My Girls: Nicole, Brooke, and Rachel");
    const avatar = getByAltText("Eric Soltys");
    const card = getByRole("heading", { level: 2, name: "Supporting Luminous" });
    const extras = getByRole("heading", { level: 2, name: "Music & shop" });
    const addons = getByRole("heading", { name: "Microsoft Store add-ons" });

    expect(about.compareDocumentPosition(creator) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(creator.textContent).not.toContain("🍁");
    expect(
      creator.compareDocumentPosition(dedication) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      dedication.compareDocumentPosition(avatar) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(avatar).toHaveAttribute("src", "eric-soltys.jpg");
    expect(avatar.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(card.compareDocumentPosition(extras) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(extras.compareDocumentPosition(addons) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("retires the moved notice", () => {
    render(SupportView);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "addons_moved_notice_done",
      value: "true",
    });
  });

  it("scrolls to the add-ons when the notice's link brought the reader", () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled;
    navigationStore.openSupport("addons");
    render(SupportView);
    expect(scrolled).toHaveBeenCalledOnce();
  });
});

describe("AddonsMovedNotice.svelte", () => {
  it("links the Store build to the add-ons", async () => {
    const open = vi.spyOn(navigationStore, "openSupport").mockImplementation(() => {});
    const { findByRole } = render(AddonsMovedNotice);
    await fireEvent.click(await findByRole("button", { name: "Take me there" }));
    expect(open).toHaveBeenCalledWith("addons");
    open.mockRestore();
  });

  it("goes away for good when dismissed", async () => {
    const { findByRole, queryByText } = render(AddonsMovedNotice);
    await fireEvent.click(await findByRole("button", { name: "Dismiss" }));
    expect(queryByText(/Add-ons have moved/)).toBeNull();
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "addons_moved_notice_done",
      value: "true",
    });
  });

  it.each([
    ["another build", "windows_setup", {}],
    ["once retired", "msix", { addons_moved_notice_done: "true" }],
  ])("shows nothing in %s", async (_case, format, settings) => {
    install(format);
    saved = settings;
    const { queryByText } = render(AddonsMovedNotice);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_all_app_settings"));
    await Promise.resolve();
    expect(queryByText(/Add-ons have moved/)).toBeNull();
  });
});
