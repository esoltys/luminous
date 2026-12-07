import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import RadioGroup from "./RadioGroup.svelte";

const options = [
  { value: "a", label: "Alpha", trailing: "12" },
  { value: "b", label: "Beta", disabled: true },
  { value: "c", label: "Gamma", description: "Third option" },
] as const;

describe("RadioGroup", () => {
  it("renders native radio inputs with unique name and notifies onchange", async () => {
    const onchange = vi.fn();
    render(RadioGroup, { options, value: "a", onchange, ariaLabel: "Letters" });

    const radios = screen.getAllByRole("radio") as HTMLInputElement[];
    expect(radios).toHaveLength(3);
    expect(radios[0].checked).toBe(true);
    expect(radios[1].disabled).toBe(true);
    expect(radios[0].name).toBeTruthy();
    expect(radios[0].name).toBe(radios[2].name);
    expect(screen.getByText("12")).toBeInTheDocument();
    expect(screen.getByText("Third option")).toBeInTheDocument();

    await fireEvent.click(radios[2]);
    expect(onchange).toHaveBeenCalledWith("c");
    expect(radios[2].checked).toBe(true);
  });

  it("supports boolean values without string coercion", async () => {
    const onchange = vi.fn();
    render(RadioGroup, {
      options: [
        { value: true, label: "Relative" },
        { value: false, label: "Absolute" },
      ],
      value: true,
      onchange,
      ariaLabel: "Path mode",
    });

    await fireEvent.click(screen.getByRole("radio", { name: "Absolute" }));
    expect(onchange).toHaveBeenCalledWith(false);
  });

  it("supports segmented variant with roving tabindex and arrow-key navigation", async () => {
    const onchange = vi.fn();
    render(RadioGroup, {
      options,
      value: "a",
      onchange,
      variant: "segmented",
      ariaLabel: "Letters",
    });

    const radios = screen.getAllByRole("radio");
    expect(radios[0]).toHaveAttribute("tabindex", "0");
    expect(radios[2]).toHaveAttribute("tabindex", "-1");

    // ArrowRight from Alpha skips disabled Beta and selects Gamma
    await fireEvent.keyDown(radios[0], { key: "ArrowRight" });
    expect(onchange).toHaveBeenCalledWith("c");
    expect(radios[2]).toHaveAttribute("aria-checked", "true");
    expect(radios[2]).toHaveAttribute("tabindex", "0");

    // ArrowRight from Gamma wraps back to Alpha
    await fireEvent.keyDown(radios[2], { key: "ArrowRight" });
    expect(onchange).toHaveBeenCalledWith("a");
  });

  it("disables all options when group disabled is true", () => {
    render(RadioGroup, {
      options,
      value: "a",
      variant: "segmented",
      disabled: true,
      ariaLabel: "Letters",
    });

    for (const radio of screen.getAllByRole("radio")) {
      expect(radio).toBeDisabled();
    }
  });
});
