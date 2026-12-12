import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import SettingsDetailModal from "./SettingsDetailModal.svelte";

const snip = (html: string) => createRawSnippet(() => ({ render: () => html }));

function renderModal(onClose = vi.fn()) {
  render(SettingsDetailModal, {
    title: "ListenBrainz",
    status: { kind: "ok", text: "Connected as eric" },
    icon: snip(`<span data-testid="logo">L</span>`),
    headerActions: snip(`<button type="button">Extra</button>`),
    onClose,
    children: snip(`<p>Body content</p>`),
  });
  return onClose;
}

describe("SettingsDetailModal", () => {
  it("renders title, status text as subtitle, icon, header actions and body", () => {
    renderModal();
    expect(screen.getByRole("dialog", { name: "ListenBrainz" })).toBeInTheDocument();
    expect(screen.getByText("Connected as eric")).toBeInTheDocument();
    expect(screen.getByTestId("logo")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Extra" })).toBeInTheDocument();
    expect(screen.getByText("Body content")).toBeInTheDocument();
  });

  it("closes on Escape", async () => {
    const onClose = renderModal();
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledOnce();
  });
});
