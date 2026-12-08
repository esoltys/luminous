import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { createRawSnippet } from "svelte";
import { render, screen, fireEvent } from "@testing-library/svelte";
import RowCard from "./RowCard.svelte";
import { cardAppearanceContext } from "../utils/cardAppearance";

const body = createRawSnippet(() => ({ render: () => `<span>Row title</span>` }));
const prefix = createRawSnippet(() => ({ render: () => `<span data-testid="prefix">1</span>` }));
const leading = createRawSnippet(() => ({
  render: () => `<span data-testid="leading">Art</span>`,
}));
const trailing = createRawSnippet(() => ({
  render: () => `<span data-testid="trailing">12 songs</span>`,
}));
const suffix = createRawSnippet(() => ({
  render: () => `<button type="button" data-testid="suffix">Menu</button>`,
}));

describe("RowCard", () => {
  it("wraps CardShell with boxed rowClasses by default and plain when provided", () => {
    const { container } = render(RowCard, { label: "Row", children: body });
    const root = container.firstElementChild as HTMLElement;
    expect(root.classList).toContain("bg-brand-sidebar");
    expect(root.classList).toContain("rounded-lg");

    const { container: plainContainer } = render(RowCard, {
      props: { label: "Row", children: body },
      context: cardAppearanceContext("plain"),
    });
    const plainRoot = plainContainer.firstElementChild as HTMLElement;
    expect(plainRoot.classList).not.toContain("bg-brand-sidebar");
    expect(plainRoot.classList).toContain("border-b");
  });

  it("renders prefix, leading, trailing, and suffix slots with expected z-layering", () => {
    render(RowCard, {
      label: "Row",
      prefix,
      leading,
      trailing,
      suffix,
      children: body,
    });

    expect(screen.getByTestId("prefix").parentElement!.className).toContain("z-10");
    expect(screen.getByTestId("leading").parentElement!.className).toContain("z-[1]");
    expect(screen.getByText("Row title").parentElement!.className).toContain("z-[1]");
    expect(screen.getByTestId("trailing").parentElement!.className).toContain("z-[1]");
    expect(screen.getByTestId("suffix").parentElement!.className).toContain("z-10");
  });

  it("draws clamped progressPercent accent bar only when > 0", () => {
    const { queryByTestId, rerender } = render(RowCard, {
      label: "Row",
      progressPercent: 0,
      children: body,
    });
    expect(queryByTestId("stats-accent-bar")).not.toBeInTheDocument();

    rerender({ label: "Row", progressPercent: 140, children: body });
    const bar = screen.getByTestId("stats-accent-bar");
    expect(bar).toHaveStyle("width: 100%;");
  });

  it("forwards primary click and disabled state to CardShell", async () => {
    const onclick = vi.fn();
    render(RowCard, { label: "Abbey Road", onclick, children: body });
    await fireEvent.click(screen.getByRole("button", { name: "Abbey Road" }));
    expect(onclick).toHaveBeenCalledOnce();

    render(RowCard, { label: "Disabled row", disabled: true, children: body });
    expect(screen.getByRole("button", { name: "Disabled row" })).toBeDisabled();
  });
});
