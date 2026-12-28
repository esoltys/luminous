import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import SettingsGeneral from "./SettingsGeneral.svelte";
import { invoke } from "@tauri-apps/api/core";
import { i18n } from "../stores/i18n.svelte";
import { prefs } from "../stores/prefs.svelte";
import { toastStore } from "../stores/toast.svelte";
import { tick } from "svelte";

describe("SettingsGeneral.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    i18n.currentLocale = "en-CA";
  });

  it("lists every registered UI language by its own name and switches on pick", async () => {
    const { findByLabelText } = render(SettingsGeneral);
    const select = (await findByLabelText(/Language/, { selector: "select" })) as HTMLSelectElement;
    expect([...select.options].map((o) => [o.value, o.textContent?.trim()])).toEqual([
      ["en-CA", "English (Canada)"],
      ["fr-CA", "Français (Canada)"],
      ["──────────", "──────────"],
      ["de", "Deutsch"],
      ["en-GB", "English (United Kingdom)"],
      ["en-US", "English (United States)"],
      ["es", "Español"],
      ["fr", "Français"],
      ["it", "Italiano"],
      ["pt-BR", "Português (Brasil)"],
      ["ru", "Русский"],
      ["uk", "Українська"],
      ["ar", "العربية"],
      ["hi", "हिन्दी"],
      ["zh-Hans", "中文（简体）"],
    ]);

    await fireEvent.change(select, { target: { value: "fr-CA" } });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_app_setting", { key: "language", value: "fr-CA" });
    });
  });

  it("sets the seek bar style (#3353)", async () => {
    const setSpy = vi.spyOn(prefs, "setSeekBarMode").mockImplementation(() => {});
    const { getByLabelText } = render(SettingsGeneral);

    await fireEvent.change(getByLabelText("Seek bar"), { target: { value: "bands" } });

    expect(setSpy).toHaveBeenCalledWith("bands");
  });

  it("has no separate manual language picker", async () => {
    const { queryByLabelText } = render(SettingsGeneral);
    expect(queryByLabelText("User manual language")).toBeNull();
  });

  describe("formats card (#3401)", () => {
    beforeEach(() => {
      prefs.dateFormat = "default";
      prefs.timeFormat = "default";
      prefs.weekStartChoice = "default";
    });

    it("shows what each default means", () => {
      const { getByLabelText, getByRole } = render(SettingsGeneral);
      const week = getByLabelText("Start the week with") as HTMLSelectElement;
      expect(week.value).toBe("default");
      expect(week.options[0].textContent?.trim()).toBe("Default (Sunday)");
      expect(getByRole("switch", { name: "24-hour time" })).not.toBeChecked();
    });

    it("saves a choice, with the week day in effect", async () => {
      const { getByLabelText, getByRole } = render(SettingsGeneral);
      await fireEvent.change(getByLabelText("Date format"), { target: { value: "iso" } });
      await fireEvent.change(getByLabelText("Start the week with"), {
        target: { value: "saturday" },
      });
      await fireEvent.click(getByRole("switch", { name: "24-hour time" }));

      expect(invoke).toHaveBeenLastCalledWith(
        "set_ui_preferences",
        expect.objectContaining({
          prefs: expect.objectContaining({
            date_format: "iso",
            week_start: "saturday",
            week_start_choice: "saturday",
            time_format: "24",
          }),
        }),
      );
    });
  });

  describe("auto-playlists card (#2131)", () => {
    it("lists a toggle per family, on by default, with tempo detection under BPM", () => {
      const { getByRole, getAllByRole } = render(SettingsGeneral);
      const labels = getAllByRole("switch").map((el) => el.getAttribute("aria-label"));
      expect(labels).toEqual([
        "Discover artists",
        "24-hour time",
        "Genre",
        "Decade",
        "Artist tags",
        "BPM",
        "Detect tempo and key",
        "Language",
        "Country",
        "Moment mix",
      ]);
      expect(getByRole("switch", { name: "Genre" })).toBeChecked();
      expect(getByRole("switch", { name: "Detect tempo and key" })).not.toBeChecked();
      expect(getByRole("switch", { name: "Discover artists" })).toBeChecked();
    });

    it("persists the Discover Artists toggle (#2297)", async () => {
      prefs.discoverEnabled = true;
      const { getByRole } = render(SettingsGeneral);
      await fireEvent.click(getByRole("switch", { name: "Discover artists" }));

      expect(prefs.discoverEnabled).toBe(false);
      expect(invoke).toHaveBeenCalledWith(
        "set_ui_preferences",
        expect.objectContaining({
          prefs: expect.objectContaining({ discover_enabled: false }),
        }),
      );
    });

    it("persists a family toggle, then re-syncs the auto-playlists", async () => {
      prefs.autoPlaylists.decade = true;
      const { getByRole } = render(SettingsGeneral);
      await fireEvent.click(getByRole("switch", { name: "Decade" }));

      expect(prefs.autoPlaylists.decade).toBe(false);
      expect(invoke).toHaveBeenCalledWith(
        "set_ui_preferences",
        expect.objectContaining({
          prefs: expect.objectContaining({ auto_playlists_decade: false }),
        }),
      );
      await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("sync_all_auto_playlists"));
      const calls = vi.mocked(invoke).mock.calls.map((c) => c[0]);
      expect(calls.indexOf("set_ui_preferences")).toBeLessThan(
        calls.indexOf("sync_all_auto_playlists"),
      );
      prefs.autoPlaylists.decade = true;
    });
  });

  describe("notification batching waits (#2424)", () => {
    beforeEach(() => {
      toastStore.preferences = {};
      toastStore.batchWaits = {};
    });

    it("offers a wait only for library changes, devices and playback", () => {
      const { getAllByLabelText } = render(SettingsGeneral);
      const labels = getAllByLabelText(/^How often to show /).map((el) =>
        el.getAttribute("aria-label"),
      );
      expect(labels).toEqual([
        "How often to show Library changes",
        "How often to show Devices and sync",
        "How often to show Playback and audio output",
      ]);
    });

    it("saves a picked wait and disables it while the type is off", async () => {
      const { getByLabelText } = render(SettingsGeneral);
      const wait = getByLabelText("How often to show Devices and sync") as HTMLSelectElement;
      expect(wait.value).toBe("0");

      await fireEvent.change(wait, { target: { value: "60" } });
      expect(toastStore.batchWaitFor("devices")).toBe(60);
      expect(invoke).toHaveBeenCalledWith("set_app_setting", {
        key: "notification_batch_waits",
        value: JSON.stringify({ devices: 60 }),
      });

      toastStore.setPreference("devices", "off");
      await tick();
      expect(wait).toBeDisabled();
    });
  });
});
