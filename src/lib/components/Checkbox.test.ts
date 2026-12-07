import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import Checkbox from "./Checkbox.svelte";

describe("Checkbox", () => {
  it("renders a labelled checkbox and notifies onchange", async () => {
    const onchange = vi.fn();
    render(Checkbox, { checked: false, onchange, label: "Include lyrics" });

    const box = screen.getByRole("checkbox", { name: "Include lyrics" }) as HTMLInputElement;
    expect(box.checked).toBe(false);

    await fireEvent.click(box);
    expect(onchange).toHaveBeenCalledWith(true);
    expect(box.checked).toBe(true);
  });

  it("supports indeterminate state and id forwarding", () => {
    render(Checkbox, {
      id: "comp-flag",
      checked: false,
      indeterminate: true,
      label: "Compilation",
    });

    const box = screen.getByRole("checkbox", { name: "Compilation" }) as HTMLInputElement;
    expect(box.id).toBe("comp-flag");
    expect(box.indeterminate).toBe(true);
  });

  it("renders description and aligns checkbox to start", () => {
    render(Checkbox, {
      checked: true,
      label: "Delete from disk",
      description: "Moves files to trash",
    });

    expect(screen.getByText("Moves files to trash")).toBeInTheDocument();
    const box = screen.getByRole("checkbox");
    expect(box.className).toContain("mt-0.5");
  });

  it("disables the input and dims the label when disabled", () => {
    const { container } = render(Checkbox, {
      checked: true,
      disabled: true,
      label: "Locked option",
    });

    const box = screen.getByRole("checkbox") as HTMLInputElement;
    expect(box.disabled).toBe(true);
    expect(container.querySelector("label")?.className).toContain("opacity-50");
  });

  it("renders custom children snippet", () => {
    const children = createRawSnippet(() => ({
      render: () => '<span data-testid="custom-label">Custom row</span>',
    }));

    render(Checkbox, { checked: false, children });
    expect(screen.getByTestId("custom-label")).toHaveTextContent("Custom row");
  });
});
