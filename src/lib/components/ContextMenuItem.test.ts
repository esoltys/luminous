import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { createRawSnippet } from "svelte";
import { render, screen } from "@testing-library/svelte";
import ContextMenuItem from "./ContextMenuItem.svelte";

const noop = () => {};

describe("ContextMenuItem", () => {
  it("is a plain menuitem without aria-checked by default", () => {
    render(ContextMenuItem, { label: "Play", onclick: noop });
    const item = screen.getByRole("menuitem", { name: "Play" });
    expect(item).not.toHaveAttribute("aria-checked");
  });

  it("is a menuitemcheckbox with aria-checked when checked is set", () => {
    render(ContextMenuItem, { label: "Show bitrate", checked: true, onclick: noop });
    expect(screen.getByRole("menuitemcheckbox")).toHaveAttribute("aria-checked", "true");
  });

  it("is a menuitemradio with radio, and aria-checked follows checked", () => {
    render(ContextMenuItem, { label: "Dark", radio: true, checked: false, onclick: noop });
    expect(screen.getByRole("menuitemradio")).toHaveAttribute("aria-checked", "false");
  });

  it("renders trailing content and needs no icon", () => {
    const trailing = createRawSnippet(() => ({ render: () => "<span>Active</span>" }));
    render(ContextMenuItem, { label: "Chill", trailing, onclick: noop });
    expect(screen.getByRole("menuitem")).toHaveTextContent(/Chills*Active/);
  });
});
