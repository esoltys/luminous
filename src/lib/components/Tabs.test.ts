import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, fireEvent, screen } from "@testing-library/svelte";
import Tabs from "./Tabs.svelte";

const options = [
  { value: "a", label: "Alpha", title: "First tab" },
  { value: "b", label: "Beta" },
  { value: "c", label: "Gamma", title: "Third tab" },
];

function setup(props: Partial<{ value: string; disabled: boolean }> = {}) {
  const onChange = vi.fn();
  render(Tabs, { options, value: "a", onChange, ariaLabel: "Letters", ...props });
  return onChange;
}

describe("Tabs", () => {
  it("names the tablist with ariaLabel", () => {
    setup();
    expect(screen.getByRole("tablist", { name: "Letters" })).toBeInTheDocument();
  });

  it("marks only the selected value", () => {
    setup({ value: "b" });
    expect(screen.getByRole("tab", { name: "Alpha" })).toHaveAttribute("aria-selected", "false");
    expect(screen.getByRole("tab", { name: "Beta" })).toHaveAttribute("aria-selected", "true");
  });

  it("calls onChange with the clicked option's value", async () => {
    const onChange = setup();
    await fireEvent.click(screen.getByRole("tab", { name: "Gamma" }));
    expect(onChange).toHaveBeenCalledWith("c");
  });

  it("renders the optional title as a tooltip", () => {
    setup();
    expect(screen.getByRole("tab", { name: "Alpha" })).toHaveAttribute("title", "First tab");
    expect(screen.getByRole("tab", { name: "Beta" })).not.toHaveAttribute("title");
  });

  it("disables every tab when disabled", () => {
    setup({ disabled: true });
    for (const tab of screen.getAllByRole("tab")) expect(tab).toBeDisabled();
  });
});
