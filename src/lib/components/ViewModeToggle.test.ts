import { describe, it, expect, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import ViewModeToggle from "./ViewModeToggle.svelte";

describe("ViewModeToggle", () => {
  it("marks the active mode as pressed", () => {
    const { getByRole } = render(ViewModeToggle, { mode: "rows", onchange: vi.fn() });

    expect(getByRole("button", { name: "Row view" })).toHaveAttribute("aria-pressed", "true");
    expect(getByRole("button", { name: "Compact card view" })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    expect(getByRole("button", { name: "Card view" })).toHaveAttribute("aria-pressed", "false");
  });

  it("reports the clicked mode", async () => {
    const onchange = vi.fn();
    const { getByRole } = render(ViewModeToggle, { mode: "cards", onchange });

    await fireEvent.click(getByRole("button", { name: "Compact card view" }));
    await fireEvent.click(getByRole("button", { name: "Row view" }));
    await fireEvent.click(getByRole("button", { name: "Card view" }));

    expect(onchange.mock.calls).toEqual([["compact"], ["rows"], ["cards"]]);
  });

  it("exposes the walkthrough anchor when given one", () => {
    const { container } = render(ViewModeToggle, {
      mode: "cards",
      onchange: vi.fn(),
      walkthroughTarget: "collection-view",
    });

    expect(
      container.querySelector('[data-walkthrough-target="collection-view"]'),
    ).toBeInTheDocument();
  });
});
