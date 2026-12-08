import { render } from "@testing-library/svelte";
import { describe, it, expect } from "vitest";
import { createRawSnippet } from "svelte";
import CornerFlag from "./CornerFlag.svelte";

const testIcon = createRawSnippet((iconClass: () => string) => ({
  render: () => `<svg class="${iconClass()}" data-testid="flag-icon"></svg>`,
}));

describe("CornerFlag", () => {
  it("renders accessible role, title, and size classes", () => {
    const { getByRole, getByTestId } = render(CornerFlag, {
      props: { title: "Pinned item", size: "lg", icon: testIcon },
    });

    const flag = getByRole("img", { name: "Pinned item" });
    expect(flag.className).toContain("w-12 h-12");
    expect(flag.getAttribute("title")).toBe("Pinned item");
    expect(getByTestId("flag-icon").getAttribute("class")).toContain("w-4.5 h-4.5");
  });
});
