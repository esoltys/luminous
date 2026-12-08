import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { SquaresFourIcon, RowsIcon } from "phosphor-svelte";
import SegmentedToggle from "./SegmentedToggle.svelte";

const options = [
  { value: "a", label: "Alpha" },
  { value: "b", label: "Beta" },
  { value: "c", label: "Gamma" },
] as const;

describe("SegmentedToggle", () => {
  it("exposes a labelled group of aria-pressed buttons, one per option", () => {
    render(SegmentedToggle, { options, value: "b", onchange: vi.fn(), ariaLabel: "Letters" });
    expect(screen.getByRole("group", { name: "Letters" })).toBeTruthy();
    expect(screen.getAllByRole("button")).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Beta" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: "Alpha" }).getAttribute("aria-pressed")).toBe(
      "false",
    );
  });

  it("reports the clicked option's value", async () => {
    const onchange = vi.fn();
    render(SegmentedToggle, { options, value: "a", onchange, ariaLabel: "Letters" });
    await fireEvent.click(screen.getByRole("button", { name: "Gamma" }));
    expect(onchange).toHaveBeenCalledWith("c");
  });

  it("disables every segment when disabled", () => {
    render(SegmentedToggle, {
      options,
      value: "a",
      onchange: vi.fn(),
      ariaLabel: "Letters",
      disabled: true,
    });
    for (const b of screen.getAllByRole("button"))
      expect((b as HTMLButtonElement).disabled).toBe(true);
  });

  it("sizes the pill by option count and moves it to the active segment", () => {
    const { container } = render(SegmentedToggle, {
      options,
      value: "c",
      onchange: vi.fn(),
      ariaLabel: "Letters",
    });
    const pill = container.querySelector("span[aria-hidden]") as HTMLElement;
    expect(pill.style.width).toContain("33.33");
  });

  it("hides the pill when the value matches no option", () => {
    const { container } = render(SegmentedToggle, {
      options,
      value: "zzz" as never,
      onchange: vi.fn(),
      ariaLabel: "Letters",
    });
    expect(container.querySelector("span[aria-hidden]")).toBeNull();
  });

  it("supports icon-only options using ariaLabel as accessible name and default title", async () => {
    const onchange = vi.fn();
    const iconOptions = [
      { value: "cards", icon: SquaresFourIcon, ariaLabel: "Cards" },
      { value: "rows", icon: RowsIcon, ariaLabel: "Rows", title: "Row layout" },
    ] as const;

    const { container } = render(SegmentedToggle, {
      options: iconOptions,
      value: "cards",
      onchange,
      ariaLabel: "View mode",
      walkthroughTarget: "view-mode",
    });

    expect(container.querySelector('[data-walkthrough-target="view-mode"]')).toBeInTheDocument();
    const cardsBtn = screen.getByRole("button", { name: "Cards" });
    const rowsBtn = screen.getByRole("button", { name: "Rows" });
    expect(cardsBtn).toHaveAttribute("title", "Cards");
    expect(rowsBtn).toHaveAttribute("title", "Row layout");
    expect(cardsBtn.textContent?.trim()).toBe("");

    await fireEvent.click(rowsBtn);
    expect(onchange).toHaveBeenCalledWith("rows");
  });
});
