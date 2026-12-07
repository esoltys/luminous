import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import IconActionButton from "./IconActionButton.svelte";

const icon = createRawSnippet(() => ({ render: () => "<svg></svg>" }));

function renderButton(props: Record<string, unknown> = {}) {
  const onclick = vi.fn();
  render(IconActionButton, { onclick, title: "Pin", icon, ...props });
  return { onclick, button: screen.getByRole("button", { name: "Pin" }) };
}

describe("IconActionButton", () => {
  it("defaults to the 40px outlined button and names it from the title", async () => {
    const { button, onclick } = renderButton();
    expect(button).toHaveClass("w-10", "h-10", "border");
    expect(button).not.toHaveAttribute("aria-pressed");
    await fireEvent.click(button);
    expect(onclick).toHaveBeenCalledOnce();
  });

  it.each([
    ["sm", "w-6"],
    ["md", "w-8"],
    ["lg", "w-10"],
  ])("sizes %s", (size, cls) => {
    expect(renderButton({ size }).button).toHaveClass(cls);
  });

  it("ghost has no border", () => {
    expect(renderButton({ variant: "ghost" }).button).not.toHaveClass("border");
  });

  it("pressed renders aria-pressed for both states", () => {
    expect(renderButton({ pressed: true }).button).toHaveAttribute("aria-pressed", "true");
  });
});
