import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import Button from "./Button.svelte";

const children = createRawSnippet(() => ({ render: () => "<span>Label</span>" }));

describe("Button.svelte pressed state", () => {
  it("exposes aria-pressed and draws a ring that an unpressed toggle lacks", () => {
    const on = render(Button, { pressed: true, children }).getByRole("button");
    const off = render(Button, { pressed: false, children }).getAllByRole("button")[1];
    expect(on).toHaveAttribute("aria-pressed", "true");
    expect(off).toHaveAttribute("aria-pressed", "false");
    expect(on.className).toContain("ring-2");
    expect(off.className).not.toContain("ring-2");
  });

  it("is not a toggle when pressed is omitted", () => {
    const btn = render(Button, { children }).getByRole("button");
    expect(btn).not.toHaveAttribute("aria-pressed");
  });
});
