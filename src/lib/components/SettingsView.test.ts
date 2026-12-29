import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import SettingsView from "./SettingsView.svelte";
import { mockIpc } from "../testing/mockIpc";

mockIpc((cmd: string) => {
  if (cmd === "get_all_app_settings") {
    return Promise.resolve({ active_settings_tab: "about" });
  }
  if (cmd === "get_commit_hash") {
    return Promise.resolve("048f421");
  }
});

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn().mockResolvedValue("0.75.0"),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn().mockResolvedValue(null),
}));

describe("SettingsView.svelte", () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    const { navigationStore } = await import("../stores/navigation.svelte");
    navigationStore.settingsSubTab = "about";
  });

  it("lists the About tab first, before General", async () => {
    const { findAllByRole } = render(SettingsView);
    const tabs = await findAllByRole("tab");
    expect(tabs[0]).toHaveTextContent("About");
    expect(tabs[1]).toHaveTextContent("General");
  });

  it("defaults to the About tab and renders its content", async () => {
    const { findByText, findAllByRole } = render(SettingsView);
    expect(await findByText("Credits & dependencies")).toBeInTheDocument();
    const tabs = await findAllByRole("tab");
    expect(tabs[0]).toHaveAttribute("aria-selected", "true");
  });

  it("does not read the saved tab from the backend on mount", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { findByText } = render(SettingsView);
    await findByText("Credits & dependencies");

    expect(invoke).not.toHaveBeenCalledWith("get_all_app_settings");
  });

  it("does not save the initial tab on mount", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { findByText } = render(SettingsView);
    await findByText("Credits & dependencies");

    expect(invoke).not.toHaveBeenCalledWith("set_app_setting", expect.anything());
  });

  it("persists the active tab via set_app_setting when switching tabs", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { findByText, getByText } = render(SettingsView);
    await findByText("Credits & dependencies");

    await fireEvent.click(getByText("UI themes"));

    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "active_settings_tab",
      value: "themes",
    });
  });

  it("persists active tab as integrations when clicking Integrations tab", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { findByText, getByText } = render(SettingsView);
    await findByText("Credits & dependencies");

    await fireEvent.click(getByText("Integrations"));

    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "active_settings_tab",
      value: "integrations",
    });
  });

  it("persists active tab as system when clicking System tab", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { findByText, getByText } = render(SettingsView);
    await findByText("Credits & dependencies");

    await fireEvent.click(getByText("System"));

    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "active_settings_tab",
      value: "system",
    });
  });

  it("persists active tab as sources when clicking Sources tab", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { findByText, getByText } = render(SettingsView);
    await findByText("Credits & dependencies");

    await fireEvent.click(getByText("Sources"));

    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "active_settings_tab",
      value: "sources",
    });
  });
});
