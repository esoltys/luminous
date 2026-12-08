import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import StatusPill from "./StatusPill.svelte";

describe("StatusPill", () => {
  it("renders label, title, and default border mix style", () => {
    const { container, getByText } = render(StatusPill, {
      props: { label: "Studio FLACs", title: "Local folder" },
    });

    const pill = container.querySelector("span");
    expect(getByText("Studio FLACs")).toBeInTheDocument();
    expect(pill).toHaveAttribute("title", "Local folder");
    expect(pill?.getAttribute("style")).toContain("var(--color-brand-sidebar)");
  });

  it("applies custom borderColor, muted styling, and size variants", () => {
    const { container: mutedEl } = render(StatusPill, {
      props: { label: "Offline", size: "xs", muted: true, borderColor: "#8b5cf6" },
    });

    const pill = mutedEl.querySelector("span");
    expect(pill?.classList.contains("text-[10px]")).toBe(true);
    expect(pill?.classList.contains("border-dashed")).toBe(true);
    expect(pill?.getAttribute("style")).toMatch(/139,\s*92,\s*246/);
  });
});
