import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import CardShell from "./CardShell.svelte";

const body = createRawSnippet(() => ({
  render: () => `<span>Visible content</span>`,
}));

describe("CardShell", () => {
  it("exposes one named button as the primary action", async () => {
    const onclick = vi.fn();
    render(CardShell, { label: "Abbey Road, The Beatles", onclick, children: body });
    const button = screen.getByRole("button", { name: "Abbey Road, The Beatles" });
    await fireEvent.click(button);
    expect(onclick).toHaveBeenCalledOnce();
    expect(screen.getAllByRole("button")).toHaveLength(1);
  });

  it("keeps the visible content outside the button", () => {
    render(CardShell, { label: "Card", children: body });
    expect(screen.getByRole("button").contains(screen.getByText("Visible content"))).toBe(false);
  });

  it("routes double-click and context menu on the whole card to its handlers", async () => {
    const ondblclick = vi.fn();
    const oncontextmenu = vi.fn();
    render(CardShell, { label: "Card", ondblclick, oncontextmenu, children: body });
    // The menu key and Shift+F10 dispatch contextmenu from the focused button; a right-click
    // on inner content bubbles from there too.
    await fireEvent.contextMenu(screen.getByRole("button"));
    await fireEvent.contextMenu(screen.getByText("Visible content"));
    await fireEvent.dblClick(screen.getByText("Visible content"));
    expect(oncontextmenu).toHaveBeenCalledTimes(2);
    expect(ondblclick).toHaveBeenCalledOnce();
  });

  it("disables the primary action", () => {
    render(CardShell, { label: "Card", disabled: true, children: body });
    expect(screen.getByRole("button")).toBeDisabled();
  });
});
