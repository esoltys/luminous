import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import AppLogo from "./AppLogo.svelte";
import { navigationStore } from "../stores/navigation.svelte";

describe("AppLogo.svelte (#2472)", () => {
  it("shows the static app icon and opens Settings > About when clicked", async () => {
    const openSettings = vi.spyOn(navigationStore, "openSettings").mockImplementation(() => {});
    const { container, getByRole } = render(AppLogo);

    expect(container.querySelector("img")?.getAttribute("src")).toBe("/app-icon.svg");
    await fireEvent.click(getByRole("button", { name: "About Luminous" }));

    expect(openSettings).toHaveBeenCalledWith("about");
    openSettings.mockRestore();
  });
});
