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
    expect(on.className).toContain("pressed-ring");
    expect(off.className).not.toContain("pressed-ring");
  });

  it("is not a toggle when pressed is omitted", () => {
    const btn = render(Button, { children }).getByRole("button");
    expect(btn).not.toHaveAttribute("aria-pressed");
  });
});

describe("Button.svelte variants, sizes, and attribute forwarding", () => {
  it("supports ghost variant and lg size", () => {
    const btn = render(Button, { variant: "ghost", size: "lg", children }).getByRole("button");
    expect(btn.className).toContain("hover:bg-brand-main");
    expect(btn.className).toContain("px-5");
    expect(btn.className).not.toContain("border ");
  });

  it("forwards standard button attributes such as data-testid and aria-busy", () => {
    const btn = render(Button, {
      "data-testid": "my-btn",
      "aria-busy": true,
      children,
    }).getByTestId("my-btn");
    expect(btn).toHaveAttribute("aria-busy", "true");
  });
});
