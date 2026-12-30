import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, waitFor, within } from "@testing-library/svelte";
import SettingsThemes from "./SettingsThemes.svelte";
import { themeStore, LUMINOUS_DARK_COLORS, type Theme } from "../stores/theme.svelte";
import { open, save } from "@tauri-apps/plugin-dialog";
import { addonsStore } from "../stores/addons.svelte";
import { playerStore } from "../stores/player.svelte";
import { sampleSong } from "../testing/storyData";

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
  save: vi.fn(),
}));

const FALLBACK = {
  vibrant: "#88c0d0",
  lightVibrant: "#8fbcbb",
  darkVibrant: "#5e81ac",
  muted: "#4c566a",
  lightMuted: "#d8dee9",
  darkMuted: "#2e3440",
  isLight: false,
  primary: "#2e3440",
  sidebar: "#242933",
  playerbar: "#2b303c",
  accent: "#88c0d0",
  accentHover: "#8fbcbb",
  border: "#3b4252",
};

describe("SettingsThemes.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    themeStore.customThemes = [];
    themeStore.colorSchemeMode = "system";
  });

  it("leaves the add-ons to Supporting Luminous", async () => {
    addonsStore.applyEvent({ id: "mothman", state: "unowned" });
    const { findByText, queryByText } = render(SettingsThemes);
    await findByText("Predefined themes");
    expect(queryByText("Microsoft Store add-ons")).toBeNull();
    addonsStore.statuses = {};
  });

  it("renders Dynamic Themes row and footnotes for Luminous and System", async () => {
    const { findByText } = render(SettingsThemes);
    expect(await findByText("Dynamic themes")).toBeInTheDocument();
    expect(
      await findByText(/^Nothing playing, so these are the default colours/),
    ).toBeInTheDocument();
    expect(
      await findByText("Switches between light and dark to match your OS"),
    ).toBeInTheDocument();
  });

  it("shows the cover only while the Luminous palette comes from it", async () => {
    themeStore.activeThemeId = "system";
    playerStore.currentSong = { ...sampleSong, art_manual: "https://example.test/cover.jpg" };
    themeStore.artworkColors = null;
    const { queryByAltText, queryByText, getAllByTitle } = render(SettingsThemes);
    expect(queryByAltText("Album art")).not.toBeInTheDocument();
    expect(queryByText(/^No album art to take colours from/)).toBeInTheDocument();

    themeStore.artworkColors = { ...FALLBACK, primary: "#123456" };
    await waitFor(() => expect(queryByAltText("Album art")).toBeInTheDocument());
    // The Luminous card's swatches follow the art even with another theme active.
    expect(getAllByTitle("Main background")[0]).toHaveStyle({ backgroundColor: "#123456" });

    playerStore.currentSong = undefined;
    themeStore.artworkColors = null;
  });

  it("renders a Light/Dark/Auto segmented control scoped to the System theme card", async () => {
    const { findByRole } = render(SettingsThemes);
    const group = await findByRole("group", { name: "Select theme" });
    expect(group).toBeInTheDocument();

    const scoped = within(group);
    const lightBtn = scoped.getByRole("button", { name: /light/i });
    const darkBtn = scoped.getByRole("button", { name: /dark/i });
    const systemBtn = scoped.getByRole("button", { name: "Auto" });
    expect(lightBtn).toBeInTheDocument();
    expect(darkBtn).toBeInTheDocument();
    expect(systemBtn).toBeInTheDocument();
    expect(systemBtn).toHaveAttribute("aria-pressed", "true");
  });

  it("highlights no mode while another theme is active", async () => {
    themeStore.activeThemeId = "dynamic-artwork";

    const { findByRole } = render(SettingsThemes);
    const group = await findByRole("group", { name: "Select theme" });
    for (const button of within(group).getAllByRole("button")) {
      expect(button).toHaveAttribute("aria-pressed", "false");
    }
  });

  it("choosing a mode pins it and selects the System theme", async () => {
    themeStore.activeThemeId = "dynamic-artwork";

    const { findByRole } = render(SettingsThemes);
    const group = await findByRole("group", { name: "Select theme" });
    await fireEvent.click(within(group).getByRole("button", { name: /dark/i }));

    expect(themeStore.colorSchemeMode).toBe("dark");
    expect(themeStore.activeThemeId).toBe("system");
  });

  it("triggers file dialog and themeStore.importTheme on Import Theme click", async () => {
    const importedTheme: Theme = {
      id: "custom-imported-999",
      name: "Retrowave",
      colors: { ...LUMINOUS_DARK_COLORS },
      isCustom: true,
    };
    vi.mocked(open).mockResolvedValueOnce("/path/to/Retrowave.json");
    const importSpy = vi.spyOn(themeStore, "importTheme").mockResolvedValueOnce(importedTheme);

    const { getAllByRole } = render(SettingsThemes);
    const importBtns = getAllByRole("button", { name: /import theme/i });
    expect(importBtns.length).toBeGreaterThan(0);

    await fireEvent.click(importBtns[0]);

    expect(open).toHaveBeenCalledWith(
      expect.objectContaining({
        multiple: false,
        filters: [{ name: "Theme (*.json)", extensions: ["json"] }],
      }),
    );
    expect(importSpy).toHaveBeenCalledWith("/path/to/Retrowave.json");
  });

  it("triggers save dialog and themeStore.exportTheme on Export click in custom themes grid", async () => {
    const customTheme: Theme = {
      id: "custom-vapor",
      name: "Vaporwave",
      colors: { ...LUMINOUS_DARK_COLORS },
      isCustom: true,
    };
    themeStore.customThemes = [customTheme];

    vi.mocked(save).mockResolvedValueOnce("/path/to/exported-vapor.json");
    const exportSpy = vi.spyOn(themeStore, "exportTheme").mockResolvedValueOnce();

    const { getByTitle } = render(SettingsThemes);
    const exportBtn = getByTitle("Export theme");
    expect(exportBtn).toBeInTheDocument();

    await fireEvent.click(exportBtn);

    expect(save).toHaveBeenCalledWith(
      expect.objectContaining({
        defaultPath: "Vaporwave.json",
        filters: [{ name: "Theme (*.json)", extensions: ["json"] }],
      }),
    );
    expect(exportSpy).toHaveBeenCalledWith(customTheme, "/path/to/exported-vapor.json");
  });

  it("applies matching auto-fill responsive grid classes to predefined themes", async () => {
    const { findByText } = render(SettingsThemes);
    const predefinedHeading = await findByText("Predefined themes");
    const predefinedGrid = predefinedHeading.nextElementSibling;
    expect(predefinedGrid).not.toBeNull();
    expect(predefinedGrid?.className).toContain("grid-cols-[repeat(auto-fill,minmax(160px,1fr))]");
  });

  it("sets aria-pressed and type=button on static predefined theme buttons", async () => {
    themeStore.activeThemeId = "ruby-red";
    const { getByRole } = render(SettingsThemes);

    const rubyBtn = getByRole("button", { name: "Ruby Red" });
    const nordicBtn = getByRole("button", { name: "Nordic Blue" });

    expect(rubyBtn).toHaveAttribute("type", "button");
    expect(rubyBtn).toHaveAttribute("aria-pressed", "true");
    expect(nordicBtn).toHaveAttribute("type", "button");
    expect(nordicBtn).toHaveAttribute("aria-pressed", "false");

    themeStore.activeThemeId = "nordic-blue";
    await waitFor(() => {
      expect(rubyBtn).toHaveAttribute("aria-pressed", "false");
      expect(nordicBtn).toHaveAttribute("aria-pressed", "true");
    });
  });

  it("applies container-responsive grid classes to custom theme builder", async () => {
    const { getByRole, findByText } = render(SettingsThemes);
    await fireEvent.click(getByRole("button", { name: "New theme…" }));
    const mainBgLabel = await findByText("Main background");
    const colorGrid = mainBgLabel.closest(".grid");
    expect(colorGrid).not.toBeNull();
    expect(colorGrid?.className).toContain("grid-cols-1");
    expect(colorGrid?.className).toContain("@md:grid-cols-2");
    expect(colorGrid?.className).toContain("@2xl:grid-cols-3");
  });
});

describe("SettingsThemes.svelte theme builder", () => {
  it("opens the builder from New theme and closes it on Cancel", async () => {
    const { getByRole, queryByLabelText } = render(SettingsThemes);
    expect(queryByLabelText("Theme name")).not.toBeInTheDocument();

    await fireEvent.click(getByRole("button", { name: "New theme…" }));
    expect(queryByLabelText("Theme name")).toBeInTheDocument();

    await fireEvent.click(getByRole("button", { name: "Cancel" }));
    expect(queryByLabelText("Theme name")).not.toBeInTheDocument();
  });
});
