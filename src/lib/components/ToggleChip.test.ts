import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import ToggleChip from "./ToggleChip.svelte";
import ToggleChipGroup from "./ToggleChipGroup.svelte";

const textSnippet = (text: string) =>
  createRawSnippet(() => ({
    render: () => `<span>${text}</span>`,
  }));

describe("ToggleChip", () => {
  it("renders aria-pressed reflecting pressed state", () => {
    const { rerender } = render(ToggleChip, {
      pressed: false,
      children: textSnippet("Ignored (3)"),
    });
    const btn = screen.getByRole("button", { name: "Ignored (3)" });
    expect(btn.getAttribute("aria-pressed")).toBe("false");
    expect(btn.getAttribute("aria-checked")).toBeNull();

    rerender({ pressed: true, children: textSnippet("Ignored (3)") });
    expect(btn.getAttribute("aria-pressed")).toBe("true");
  });

  it("includes a non-colour-only ring when pressed", () => {
    const { rerender } = render(ToggleChip, {
      pressed: true,
      children: textSnippet("Rock"),
    });
    const btn = screen.getByRole("button", { name: "Rock" });
    expect(btn.className).toContain("pressed-ring");

    rerender({ pressed: false, children: textSnippet("Rock") });
    expect(btn.className).not.toContain("pressed-ring");
  });

  it("calls onclick and respects disabled", async () => {
    const onclick = vi.fn();
    const { rerender } = render(ToggleChip, {
      pressed: false,
      onclick,
      children: textSnippet("Jazz"),
    });
    const btn = screen.getByRole("button", { name: "Jazz" }) as HTMLButtonElement;
    await fireEvent.click(btn);
    expect(onclick).toHaveBeenCalledTimes(1);

    rerender({ pressed: false, disabled: true, onclick, children: textSnippet("Jazz") });
    expect(btn.disabled).toBe(true);
    btn.click();
    expect(onclick).toHaveBeenCalledTimes(1);
  });
});

describe("ToggleChipGroup", () => {
  const options = [
    { value: "all", label: "All" },
    { value: "high", label: "High" },
    { value: "low", label: "Low" },
  ] as const;

  it("renders a radiogroup of radio chips with aria-checked", () => {
    render(ToggleChipGroup, {
      options,
      value: "high",
      onchange: vi.fn(),
      ariaLabel: "Severity",
    });

    expect(screen.getByRole("radiogroup", { name: "Severity" })).toBeTruthy();
    const radios = screen.getAllByRole("radio");
    expect(radios).toHaveLength(3);
    expect(radios[0].getAttribute("aria-checked")).toBe("false");
    expect(radios[0].getAttribute("aria-pressed")).toBeNull();
    expect(radios[1].getAttribute("aria-checked")).toBe("true");
    expect(radios[1].getAttribute("tabindex")).toBe("0");
    expect(radios[0].getAttribute("tabindex")).toBe("-1");
  });

  it("leaves all radios unchecked and puts tabindex=0 on the first enabled chip when value is unmatched", () => {
    render(ToggleChipGroup, {
      options,
      value: "custom" as never,
      onchange: vi.fn(),
      ariaLabel: "Severity",
    });
    const radios = screen.getAllByRole("radio");
    for (const r of radios) expect(r.getAttribute("aria-checked")).toBe("false");
    expect(radios[0].getAttribute("tabindex")).toBe("0");
    expect(radios[1].getAttribute("tabindex")).toBe("-1");
  });

  it("supports arrow-key navigation and skips disabled options", async () => {
    const onchange = vi.fn();
    render(ToggleChipGroup, {
      options: [
        { value: "all", label: "All" },
        { value: "high", label: "High", disabled: true },
        { value: "low", label: "Low" },
      ],
      value: "all",
      onchange,
      ariaLabel: "Severity",
    });

    const first = screen.getByRole("radio", { name: "All" });
    first.focus();
    await fireEvent.keyDown(first, { key: "ArrowRight" });
    expect(onchange).toHaveBeenCalledWith("low");
  });

  it("forwards testIdPrefix and option title to radio buttons", () => {
    render(ToggleChipGroup, {
      options: [
        { value: "all", label: "All", title: "Show all items" },
        { value: "high", label: "High" },
      ],
      value: "all",
      onchange: vi.fn(),
      ariaLabel: "Severity",
      testIdPrefix: "sev",
    });

    const allBtn = screen.getByTestId("sev-all");
    expect(allBtn.getAttribute("title")).toBe("Show all items");
    expect(allBtn.className).toContain("pressed-ring");
    expect(screen.getByTestId("sev-high").className).not.toContain("pressed-ring");
  });
});
