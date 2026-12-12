import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import SettingsToggleRow from "./SettingsToggleRow.svelte";

describe("SettingsToggleRow", () => {
  it("shows the hint and names the toggle after the label", () => {
    render(SettingsToggleRow, {
      label: "Show album",
      hint: "Include the album name",
      checked: true,
      onchange: vi.fn(),
    });
    expect(screen.getByText("Include the album name")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Show album" })).toBeChecked();
  });

  it("reports the new value when toggled", async () => {
    const onchange = vi.fn();
    render(SettingsToggleRow, {
      label: "Show album",
      hint: "Include the album name",
      checked: false,
      onchange,
    });
    await fireEvent.click(screen.getByRole("switch", { name: "Show album" }));
    expect(onchange).toHaveBeenCalledWith(true);
  });
});
