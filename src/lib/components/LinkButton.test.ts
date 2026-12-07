import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import LinkButton from "./LinkButton.svelte";

const textSnippet = (text: string) =>
  createRawSnippet(() => ({
    render: () => `<span>${text}</span>`,
  }));

describe("LinkButton.svelte", () => {
  it("renders with plain tone by default and calls onclick", async () => {
    const onclick = vi.fn();
    render(LinkButton, {
      onclick,
      title: "Open artist",
      children: textSnippet("Boards of Canada"),
    });

    const btn = screen.getByRole("button", { name: "Boards of Canada" });
    expect(btn).toHaveAttribute("type", "button");
    expect(btn).toHaveAttribute("title", "Open artist");
    expect(btn).toHaveClass("hover:underline", "hover:text-brand-accent-text");
    expect(btn).not.toHaveClass("text-brand-accent-text");

    await fireEvent.click(btn);
    expect(onclick).toHaveBeenCalledOnce();
  });

  it("applies accent tone classes", () => {
    render(LinkButton, {
      tone: "accent",
      onclick: vi.fn(),
      children: textSnippet("ListenBrainz"),
    });

    const btn = screen.getByRole("button", { name: "ListenBrainz" });
    expect(btn).toHaveClass(
      "text-brand-accent-text",
      "hover:text-brand-accent-text-hover",
      "hover:underline",
    );
  });

  it("applies muted tone classes", () => {
    render(LinkButton, {
      tone: "muted",
      onclick: vi.fn(),
      children: textSnippet("Terms of Service"),
    });

    const btn = screen.getByRole("button", { name: "Terms of Service" });
    expect(btn).toHaveClass(
      "text-brand-text-secondary",
      "underline",
      "underline-offset-2",
      "hover:text-brand-accent-text",
    );
  });

  it("renders leading and trailing icon snippets", () => {
    const icon = createRawSnippet(() => ({
      render: () => `<svg data-testid="link-icon"></svg>`,
    }));

    const { rerender } = render(LinkButton, {
      tone: "accent",
      icon,
      onclick: vi.fn(),
      children: textSnippet("Edit"),
    });

    const btn = screen.getByRole("button", { name: "Edit" });
    expect(btn).toHaveClass("inline-flex", "items-center", "gap-1");
    expect(btn.firstElementChild).toHaveAttribute("data-testid", "link-icon");

    rerender({
      tone: "accent",
      icon,
      iconPosition: "end",
      onclick: vi.fn(),
      children: textSnippet("Edit"),
    });

    expect(btn.lastElementChild).toHaveAttribute("data-testid", "link-icon");
  });

  it("forwards disabled and aria attributes and suppresses native clicks when disabled", () => {
    const onclick = vi.fn();
    render(LinkButton, {
      disabled: true,
      "aria-expanded": false,
      onclick,
      children: textSnippet("Add"),
    });

    const btn = screen.getByRole("button", { name: "Add" });
    expect(btn).toBeDisabled();
    expect(btn).toHaveAttribute("aria-expanded", "false");
    expect(btn).toHaveClass("disabled:opacity-40", "disabled:hover:no-underline");

    btn.click();
    expect(onclick).not.toHaveBeenCalled();
  });
});
