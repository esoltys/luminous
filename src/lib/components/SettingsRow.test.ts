import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import SettingsRow from "./SettingsRow.svelte";

const select = createRawSnippet(() => ({
  render: () => `<select id="art"><option>Keep as it is</option></select>`,
}));

describe("SettingsRow", () => {
  it("names its control after the label and shows the hint", () => {
    render(SettingsRow, {
      label: "Album art size",
      for: "art",
      hint: "Smaller art",
      children: select,
    });
    expect(screen.getByRole("combobox", { name: "Album art size" })).toBeInTheDocument();
    expect(screen.getByText("Smaller art")).toBeInTheDocument();
  });

  it("marks a warning hint with an icon, not colour alone", () => {
    const { container } = render(SettingsRow, {
      label: "Convert",
      for: "art",
      hint: "The device may not play AAC.",
      warn: true,
      children: select,
    });
    const hint = screen.getByText("The device may not play AAC.").parentElement!;
    expect(hint.querySelector("svg")).not.toBeNull();
    expect(container.querySelectorAll("p svg")).toHaveLength(1);
  });

  it("leaves the hint out when there is none", () => {
    const { container } = render(SettingsRow, {
      label: "Playlist files",
      for: "art",
      children: select,
    });
    expect(container.querySelector("p")).toBeNull();
  });
});
