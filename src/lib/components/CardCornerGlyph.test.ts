import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import { RadioIcon } from "phosphor-svelte";
import CardCornerGlyph from "./CardCornerGlyph.svelte";

describe("CardCornerGlyph.svelte", () => {
  it("is a 32px click-through glyph by default", () => {
    const { getByTestId } = render(CardCornerGlyph, { props: { icon: RadioIcon } });
    const glyph = getByTestId("card-corner-glyph");
    expect(glyph.className).toContain("pointer-events-none");
    expect(glyph.querySelector("svg")?.getAttribute("class")).toContain("w-8");
  });

  it("takes pointer events only when it has a tooltip", () => {
    const { getByTestId } = render(CardCornerGlyph, {
      props: { icon: RadioIcon, title: "Hello" },
    });
    const glyph = getByTestId("card-corner-glyph");
    expect(glyph.className).not.toContain("pointer-events-none");
    expect(glyph).toHaveAttribute("title", "Hello");
  });
});
