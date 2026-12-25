import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import AddonThemesSection from "./AddonThemesSection.svelte";
import { addonsStore, type AddonState } from "../stores/addons.svelte";
import { themeStore } from "../stores/theme.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

function setState(state: AddonState, error?: string) {
  addonsStore.applyEvent({ id: "mothman", state, error });
}

describe("AddonThemesSection.svelte", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.clearAllMocks();
    addonsStore.statuses = {};
    addonsStore.themes = {};
    addonsStore.prices = {};
    themeStore.activeThemeId = "system";
    themeStore.activeOverlayAddonId = null;
  });

  it("renders nothing while the Store is unavailable or has not reported yet", () => {
    const { container, rerender } = render(AddonThemesSection);
    expect(container.querySelector("[data-addon-card]")).toBeNull();
    expect(container.textContent).not.toContain("Add-on supporter themes");

    setState("unavailable");
    rerender({});
    expect(container.querySelector("[data-addon-card]")).toBeNull();
  });

  it("offers Get for an add-on that is not owned and starts the purchase on click", async () => {
    setState("unowned");
    const { findByRole, getByText } = render(AddonThemesSection);
    expect(getByText("Add-on supporter themes")).toBeInTheDocument();
    expect(getByText("Mothman")).toBeInTheDocument();

    await fireEvent.click(await findByRole("button", { name: "Get" }));
    expect(invoke).toHaveBeenCalledWith("acquire_addon", { id: "mothman" });
  });

  it("shows a busy, non-clickable button while the Store dialog is open and while downloading", async () => {
    setState("purchasing");
    const { findByRole, rerender } = render(AddonThemesSection);
    const waiting = await findByRole("button", { name: "Waiting for the Store…" });
    expect(waiting).toBeDisabled();
    expect(waiting).toHaveAttribute("aria-busy", "true");

    setState("downloading");
    rerender({});
    expect(await findByRole("button", { name: "Downloading…" })).toBeDisabled();
  });

  it("makes the whole card toggle the adaptive add-on once owned, with no separate Apply button", async () => {
    const setOverlaySpy = vi
      .spyOn(themeStore, "setOverlayAddon")
      .mockResolvedValue(undefined as never);
    setState("owned");
    const { findByRole, getByText, queryByRole } = render(AddonThemesSection);
    expect(getByText("Owned")).toBeInTheDocument();
    expect(queryByRole("button", { name: "Apply" })).toBeNull();

    const card = await findByRole("button", { name: /Mothman/ });
    expect(card).toHaveAttribute("aria-pressed", "false");
    await fireEvent.click(
      getByText(
        "A tiny cryptid dances along the top of the player bar. Updated to adapt to your colour theme.",
      ),
    );
    expect(setOverlaySpy).toHaveBeenCalledWith("mothman");
  });

  it("marks the card pressed when it is the active overlay add-on", async () => {
    setState("owned");
    addonsStore.register({
      id: "mothman",
      name: "Mothman",
      overlayEntry: "overlay.html",
      adaptToTheme: true,
      colors: {} as any,
    });
    themeStore.activeOverlayAddonId = "mothman";
    const { findByRole } = render(AddonThemesSection);
    expect(await findByRole("button", { name: /Mothman/ })).toHaveAttribute("aria-pressed", "true");
  });

  it("is not a clickable card before the add-on is owned", () => {
    setState("unowned");
    const { container } = render(AddonThemesSection);
    const card = container.querySelector("[data-addon-card]") as HTMLElement;
    expect(card.tagName).toBe("DIV");
    expect(card).not.toHaveAttribute("aria-pressed");
  });

  it("shows the message for the error code and re-checks ownership on Try Again", async () => {
    setState("error", "not_entitled");
    const { findByRole, getByRole } = render(AddonThemesSection);
    expect(getByRole("alert")).toHaveTextContent("The Store couldn't confirm you own this add-on.");

    await fireEvent.click(await findByRole("button", { name: "Try again" }));
    expect(invoke).toHaveBeenCalledWith("refresh_addons");
  });

  it("asks the user to go online once when the remembered key has run out", async () => {
    setState("error", "reconfirm");
    const { getByRole } = render(AddonThemesSection);
    expect(getByRole("alert")).toHaveTextContent("Go online once to re-confirm your purchase.");
  });

  it("falls back to the generic message for an unknown error code", async () => {
    setState("error", "something_new");
    const { getByRole } = render(AddonThemesSection);
    expect(getByRole("alert")).toHaveTextContent("Something went wrong. Try again.");
  });

  it("shows the Store price on the button when the add-on is not free", async () => {
    setState("unowned");
    addonsStore.prices["mothman"] = { id: "mothman", formatted: "$4.99", isFree: false };
    const { findByRole, queryByRole } = render(AddonThemesSection);
    const buy = await findByRole("button", { name: "Buy for $4.99" });
    expect(queryByRole("button", { name: "Get" })).toBeNull();

    await fireEvent.click(buy);
    expect(invoke).toHaveBeenCalledWith("acquire_addon", { id: "mothman" });
  });

  it("says Buy for Free for a free add-on and keeps Get when the Store reported no price", async () => {
    setState("unowned");
    addonsStore.prices["mothman"] = { id: "mothman", formatted: "$0.00", isFree: true };
    const { findByRole, rerender } = render(AddonThemesSection);
    expect(await findByRole("button", { name: "Buy for free" })).toBeInTheDocument();

    addonsStore.prices = {};
    rerender({});
    expect(await findByRole("button", { name: "Get" })).toBeInTheDocument();
  });

  it("Check Purchases asks the backend to refresh every add-on", async () => {
    setState("unowned");
    const { findByRole } = render(AddonThemesSection);
    await fireEvent.click(await findByRole("button", { name: "Check purchases" }));
    expect(invoke).toHaveBeenCalledWith("refresh_addons");
  });

  it("takes the swatches from the registered theme for fixed add-ons and from active theme for adaptive ones", () => {
    setState("owned");
    addonsStore.register({
      id: "mothman",
      name: "Mothman",
      overlayEntry: "overlay.html",
      adaptToTheme: false,
      colors: {
        "bg-main": "#111111",
        "bg-sidebar": "#222222",
        "bg-playerbar": "#333333",
        "color-accent": "#444444",
        "color-accent-hover": "#555555",
        "color-border": "#666666",
        "color-text-primary": "#ffffff",
        "color-text-secondary": "#eeeeee",
      },
    });
    const { container } = render(AddonThemesSection);
    const swatches = [...container.querySelectorAll("[data-addon-card] .h-8 > div")].map(
      (el) => (el as HTMLElement).style.backgroundColor,
    );
    expect(swatches).toEqual([
      "rgb(17, 17, 17)",
      "rgb(34, 34, 34)",
      "rgb(51, 51, 51)",
      "rgb(68, 68, 68)",
      "rgb(85, 85, 85)",
      "rgb(102, 102, 102)",
    ]);
  });

  it("toggles palette-adaptive add-ons via setOverlayAddon without replacing activeThemeId", async () => {
    addonsStore.applyEvent({ id: "gift-wrap", state: "owned" });
    addonsStore.register({
      id: "gift-wrap",
      name: "Gift Wrap",
      overlayEntry: "overlay.html",
      adaptToTheme: true,
      colors: {} as any,
      areaBackgrounds: {
        centralView: {
          pattern: "assets/wrap.svg",
          size: "64px 64px",
          opacity: 0.14,
          tint: "accent",
        },
      },
    });
    const setOverlaySpy = vi.spyOn(themeStore, "setOverlayAddon");

    const { container } = render(AddonThemesSection);
    const card = container.querySelector('[data-addon-card="gift-wrap"]') as HTMLButtonElement;
    expect(card).toHaveAttribute("aria-pressed", "false");

    await fireEvent.click(card);
    expect(setOverlaySpy).toHaveBeenCalledWith("gift-wrap");
    expect(themeStore.activeThemeId).toBe("system");
    expect(themeStore.areaBackgroundStyle("centralView")).toContain("mask-image");

    await fireEvent.click(card);
    expect(setOverlaySpy).toHaveBeenCalledWith(null);
  });

  it("switches cleanly between a fixed add-on and an adaptive add-on", async () => {
    addonsStore.applyEvent({ id: "mothman", state: "owned" });
    addonsStore.register({
      id: "mothman",
      name: "Mothman",
      overlayEntry: "overlay.html",
      adaptToTheme: false,
      colors: {} as any,
    });
    addonsStore.applyEvent({ id: "gift-wrap", state: "owned" });
    addonsStore.register({
      id: "gift-wrap",
      name: "Gift Wrap",
      overlayEntry: "overlay.html",
      adaptToTheme: true,
      colors: {} as any,
    });

    await themeStore.setTheme("mothman");
    expect(themeStore.activeAddon?.id).toBe("mothman");

    const { container } = render(AddonThemesSection);
    const giftWrapCard = container.querySelector(
      '[data-addon-card="gift-wrap"]',
    ) as HTMLButtonElement;
    await fireEvent.click(giftWrapCard);
    expect(themeStore.activeThemeId).toBe("system");
    expect(themeStore.activeOverlayAddonId).toBe("gift-wrap");
    expect(themeStore.activeAddon?.id).toBe("gift-wrap");

    const mothmanCard = container.querySelector('[data-addon-card="mothman"]') as HTMLButtonElement;
    await fireEvent.click(mothmanCard);
    expect(themeStore.activeThemeId).toBe("mothman");
    expect(themeStore.activeOverlayAddonId).toBeNull();
    expect(themeStore.activeAddon?.id).toBe("mothman");
  });

  it("renders a colour-free bundle card with a single Store purchase button when unowned", async () => {
    addonsStore.applyEvent({ id: "gift-wrap", state: "unowned" });
    addonsStore.applyEvent({ id: "snow-falling", state: "unowned" });
    addonsStore.applyEvent({ id: "snowflake", state: "unowned" });
    addonsStore.applyEvent({ id: "christmas-lights", state: "unowned" });
    addonsStore.prices = {
      "gift-wrap": { id: "gift-wrap", formatted: "CA$1.49", isFree: false },
    };

    const { container, findByRole } = render(AddonThemesSection);
    const bundleEl = container.querySelector(
      '[data-addon-bundle="holiday.2026.12"]',
    ) as HTMLElement;
    expect(bundleEl).toBeInTheDocument();
    expect(bundleEl.querySelector(".h-8")).toBeNull();

    const buyBtn = await findByRole("button", { name: "Buy for CA$1.49" });
    await fireEvent.click(buyBtn);
    expect(invoke).toHaveBeenCalledWith("acquire_addon", { id: "gift-wrap" });
  });

  it("displays the manifest version next to the add-in name once registered", () => {
    setState("owned");
    addonsStore.register({
      id: "mothman",
      name: "Mothman",
      version: "1.1.0",
      overlayEntry: "overlay.html",
      adaptToTheme: true,
      colors: {} as any,
    });
    addonsStore.applyEvent({ id: "gift-wrap", state: "owned" });
    addonsStore.register({
      id: "gift-wrap",
      name: "Gift Wrap",
      version: "v1.0.0",
      overlayEntry: null,
      adaptToTheme: true,
      colors: {} as any,
    });
    addonsStore.applyEvent({ id: "snow-falling", state: "unowned" });

    const { getByText } = render(AddonThemesSection);
    expect(getByText("Mothman v1.1.0")).toBeInTheDocument();
    expect(getByText("Gift Wrap v1.0.0")).toBeInTheDocument();
    expect(getByText("Snow Falling")).toBeInTheDocument();
  });

  it("offers the user guide, the preset site, and once owned, the preset folder for the visualizer", async () => {
    addonsStore.applyEvent({ id: "shader-visualizer", state: "owned" });
    const { getByRole, container } = render(AddonThemesSection);
    expect(getByRole("link", { name: /User guide/i })).toHaveAttribute(
      "href",
      "https://esoltys.dev/luminous/guide/en/#visualizer-engine",
    );
    expect(getByRole("link", { name: /milkdrop\.org/ })).toHaveAttribute(
      "href",
      "https://milkdrop.org/presets/",
    );
    await fireEvent.click(getByRole("button", { name: "Open preset folder" }));
    expect(invoke).toHaveBeenCalledWith("open_shader_preset_folder");
    expect(container.querySelector('[data-addon-card="shader-visualizer"]')).not.toBeNull();
  });
});
