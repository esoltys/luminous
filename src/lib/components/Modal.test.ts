import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { createRawSnippet } from "svelte";
import { render, fireEvent, screen } from "@testing-library/svelte";
import Modal from "./Modal.svelte";
import ConfirmDialog from "./ConfirmDialog.svelte";

const body = createRawSnippet(() => ({ render: () => `<p>Body</p>` }));

function renderModal(props: Record<string, unknown> = {}) {
  const onClose = vi.fn();
  const view = render(Modal, { props: { onClose, children: body, ...props } });
  return { onClose, ...view };
}

describe("Modal header", () => {
  it("labels the dialog with its title and shows a close button", async () => {
    const { onClose } = renderModal({ title: "Edit folder", subtitle: "Where the music lives" });

    const dialog = screen.getByRole("dialog", { name: "Edit folder" });
    expect(dialog).toBeInTheDocument();
    expect(screen.getByText("Where the music lives")).toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("stays body-only without a title", () => {
    renderModal({ ariaLabelledby: "own-heading" });

    expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
    expect(screen.getByRole("dialog")).toHaveAttribute("aria-labelledby", "own-heading");
  });

  it("disables the close button when closeDisabled", () => {
    renderModal({ title: "Saving", closeDisabled: true });
    expect(screen.getByRole("button", { name: "Close" })).toBeDisabled();
  });

  it("closes on a backdrop click only when asked to", async () => {
    const closing = renderModal({ closeOnBackdropClick: true });
    await fireEvent.click(screen.getByRole("dialog").parentElement!);
    expect(closing.onClose).toHaveBeenCalledTimes(1);
    closing.unmount();

    const staying = renderModal();
    await fireEvent.click(screen.getByRole("dialog").parentElement!);
    expect(staying.onClose).not.toHaveBeenCalled();
  });
});

describe("Modal keyboard and focus", () => {
  it("sends Escape only to the top-most open modal", async () => {
    const editor = renderModal({ title: "Editor" });
    const onCancel = vi.fn();
    const confirm = render(ConfirmDialog, {
      props: {
        title: "Clear artwork?",
        message: "This removes the cover.",
        confirmLabel: "Clear",
        cancelLabel: "Keep",
        onConfirm: vi.fn(),
        onCancel,
      },
    });

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(editor.onClose).not.toHaveBeenCalled();

    confirm.unmount();
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(editor.onClose).toHaveBeenCalledTimes(1);
  });

  it("forwards other keys to the top-most modal's onKeydown only", async () => {
    const lower = vi.fn();
    const upper = vi.fn();
    renderModal({ onKeydown: lower });
    renderModal({ onKeydown: upper });

    await fireEvent.keyDown(window, { key: "Enter" });
    expect(upper).toHaveBeenCalledTimes(1);
    expect(lower).not.toHaveBeenCalled();
  });

  it("moves focus into the dialog and restores it to the opener on close", () => {
    const opener = document.createElement("button");
    document.body.appendChild(opener);
    opener.focus();

    const { unmount } = renderModal({ title: "Focus" });
    expect(screen.getByRole("dialog")).toHaveFocus();

    unmount();
    expect(opener).toHaveFocus();
    opener.remove();
  });
});
