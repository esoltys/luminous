import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
import type { SettingsCardStatus } from "./settingsCards";

const icon = createRawSnippet(() => ({ render: () => `<span data-testid="logo">L</span>` }));

function renderCard(status: SettingsCardStatus, extra: Record<string, unknown> = {}) {
  return render(SettingsOverviewCard, {
    title: "ListenBrainz",
    blurb: "Scrobble your plays",
    status,
    icon,
    ...extra,
  });
}

describe("SettingsOverviewCard", () => {
  it("names its one button '<title> settings…' and shows title, blurb and logo", () => {
    renderCard({ kind: "off", text: "Not connected" });
    expect(screen.getAllByRole("button")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "ListenBrainz settings…" })).toBeInTheDocument();
    expect(screen.getByText("Scrobble your plays")).toBeInTheDocument();
    expect(screen.getByTestId("logo")).toBeInTheDocument();
  });

  it.each([
    ["ok", "Connected as eric"],
    ["off", "Not connected"],
    ["attention", "Sign in again"],
  ] as const)("shows an icon and the words for the %s status", (kind, text) => {
    const { container } = renderCard({ kind, text });
    expect(screen.getByText(text)).toBeInTheDocument();
    const line = container.querySelector(`[data-status-kind="${kind}"]`);
    expect(line?.querySelector("svg")).not.toBeNull();
  });

  it("calls onclick when activated", async () => {
    const onclick = vi.fn();
    renderCard({ kind: "ok", text: "Connected" }, { onclick });
    await fireEvent.click(screen.getByRole("button"));
    expect(onclick).toHaveBeenCalledOnce();
  });

  it("blocks activation when disabled", async () => {
    const onclick = vi.fn();
    renderCard({ kind: "ok", text: "Connected" }, { onclick, disabled: true });
    const button = screen.getByRole("button");
    expect(button).toBeDisabled();
    // Native click() honours `disabled`, as a browser does; fireEvent dispatches regardless.
    button.click();
    expect(onclick).not.toHaveBeenCalled();
  });

  it("renders an optional badge in the footer", () => {
    renderCard({ kind: "ok", text: "2 folders" }, { badge: "Read/write" });
    expect(screen.getByText("Read/write")).toBeInTheDocument();
  });
});
