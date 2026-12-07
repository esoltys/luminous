import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet, tick, unmount } from "svelte";
import Popover from "./Popover.svelte";
import PopoverHarness from "./PopoverStoryFrame.svelte";

describe("Popover", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  async function open(onClose = vi.fn()) {
    const view = render(PopoverHarness, { placement: "bottom", anchorClass: "top-4", onClose });
    await tick();
    await tick();
    return { onClose, ...view };
  }

  it("is a non-modal dialog named by its title", async () => {
    await open();
    const dialog = screen.getByRole("dialog", { name: "Example popover" });
    expect(dialog).not.toHaveAttribute("aria-modal");
    expect(dialog.parentElement).toBe(document.body);
  });

  it("closes on Escape", async () => {
    const { onClose } = await open();
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes on a mousedown outside, not inside or on the anchor", async () => {
    const { onClose } = await open();
    await fireEvent.mouseDown(screen.getByRole("dialog"));
    await fireEvent.mouseDown(screen.getByRole("button", { name: "Anchor" }));
    expect(onClose).not.toHaveBeenCalled();
    await fireEvent.mouseDown(document.body);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("takes focus on open and returns it to the anchor when it goes", async () => {
    const anchor = document.body.appendChild(document.createElement("button"));
    const { component } = render(Popover, {
      props: {
        anchor,
        title: "Direct",
        onClose: vi.fn(),
        children: createRawSnippet(() => ({ render: () => "<p>Body</p>" })),
      },
    });
    await tick();
    expect(screen.getByRole("dialog", { name: "Direct" })).toHaveFocus();
    // jsdom has no Web Animations, so the closing animation never ends; unmount skips it.
    unmount(component);
    expect(anchor).toHaveFocus();
  });
});
