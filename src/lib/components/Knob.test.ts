import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import Knob from "./Knob.svelte";

function renderKnob(props: Record<string, unknown> = {}) {
  const oninput = vi.fn();
  const onchange = vi.fn();
  const result = render(Knob, {
    min: -12,
    max: 0,
    step: 0.25,
    value: -6,
    label: "Fallback gain",
    suffix: "dB",
    oninput,
    onchange,
    ...props,
  });
  return { ...result, knob: result.getByRole("slider"), oninput, onchange };
}

describe("Knob", () => {
  it("is a named slider that reads out its value", () => {
    const { knob } = renderKnob();
    expect(knob).toHaveAccessibleName("Fallback gain");
    expect(knob).toHaveAttribute("aria-valuenow", "-6");
    expect(knob.getAttribute("aria-valuetext")).toMatch(/6\.0 dB$/);
  });

  it("takes its name from the visible label, or aria-label when none is shown", () => {
    const shown = renderKnob();
    expect(shown.knob).toHaveAttribute("aria-labelledby");
    expect(shown.knob).not.toHaveAttribute("aria-label");
    expect(shown.knob).toHaveAccessibleName("Fallback gain");
    shown.unmount();
    const hidden = renderKnob({ showValue: false });
    expect(hidden.knob).not.toHaveAttribute("aria-labelledby");
    expect(hidden.knob).toHaveAttribute("aria-label", "Fallback gain");
  });

  it("steps with the arrow keys and reports each press as a finished change", async () => {
    const { knob, oninput, onchange } = renderKnob();
    await fireEvent.keyDown(knob, { key: "ArrowUp" });
    await fireEvent.keyDown(knob, { key: "ArrowRight" });
    await fireEvent.keyDown(knob, { key: "ArrowLeft" });
    expect(oninput.mock.calls).toEqual([[-5.75], [-5.5], [-5.75]]);
    expect(onchange.mock.calls).toEqual(oninput.mock.calls);
  });

  it("raises with Left in a right-to-left layout, as a mirrored native slider does", async () => {
    const { knob, oninput } = renderKnob();
    // jsdom doesn't derive direction from <html dir>, so set it on the element.
    knob.style.direction = "rtl";
    await fireEvent.keyDown(knob, { key: "ArrowLeft" });
    await fireEvent.keyDown(knob, { key: "ArrowRight" });
    await fireEvent.keyDown(knob, { key: "ArrowRight" });
    expect(oninput.mock.calls).toEqual([[-5.75], [-6], [-6.25]]);
  });

  it("jumps to the ends with Home and End, a tenth of the range with Page keys, and stops at the range", async () => {
    const { knob, oninput } = renderKnob();
    await fireEvent.keyDown(knob, { key: "PageUp" });
    await fireEvent.keyDown(knob, { key: "End" });
    await fireEvent.keyDown(knob, { key: "ArrowUp" });
    await fireEvent.keyDown(knob, { key: "Home" });
    await fireEvent.keyDown(knob, { key: "PageDown" });
    expect(oninput.mock.calls).toEqual([[-4.75], [0], [-12]]);
  });

  it("ignores keys while disabled and leaves the tab order", async () => {
    const { knob, oninput } = renderKnob({ disabled: true });
    await fireEvent.keyDown(knob, { key: "ArrowUp" });
    expect(oninput).not.toHaveBeenCalled();
    expect(knob).toHaveAttribute("tabindex", "-1");
    expect(knob).toHaveAttribute("aria-disabled", "true");
  });

  it("omits the active arc at minimum and fills the 270-degree track at maximum", () => {
    const atMin = renderKnob({ value: -12 });
    expect(atMin.knob.querySelector("circle.stroke-brand-accent")).not.toBeInTheDocument();
    atMin.unmount();

    const atMax = renderKnob({ value: 0 });
    const arc = atMax.knob.querySelector("circle.stroke-brand-accent");
    expect(arc).toBeInTheDocument();
    const [active, total] = (arc?.getAttribute("stroke-dasharray") ?? "").split(" ").map(Number);
    expect(active).toBeCloseTo(total * 0.75, 2);
  });
});
