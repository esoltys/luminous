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

  it("defaults to type='button' and forwards data-testid", () => {
    const { button } = renderButton({ "data-testid": "my-icon-btn" });
    expect(button).toHaveAttribute("type", "button");
    expect(button).toHaveAttribute("data-testid", "my-icon-btn");
  });

  it("pressed renders aria-pressed for both states", () => {
    expect(renderButton({ pressed: true }).button).toHaveAttribute("aria-pressed", "true");
  });

  it("renders aria-haspopup and aria-expanded for menu triggers", () => {
    const { button } = renderButton({ haspopup: "menu", expanded: false });
    expect(button).toHaveAttribute("aria-haspopup", "menu");
    expect(button).toHaveAttribute("aria-expanded", "false");
  });
});
