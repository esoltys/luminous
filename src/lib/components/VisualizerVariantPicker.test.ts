import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { fireEvent, render } from "@testing-library/svelte";
import VisualizerVariantPicker from "./VisualizerVariantPicker.svelte";

function variants(count: number) {
  const names = Array.from({ length: count }, (_, i) => `preset ${i}.milk`);
  return {
    list: vi.fn(async () => names),
    selected: () => "preset 0.milk",
    select: vi.fn(),
    pinned: (): ReadonlySet<string> => new Set<string>(),
    setPinned: vi.fn(),
    label: (name: string) => name.replace(".milk", ""),
  };
}

describe("VisualizerVariantPicker.svelte", () => {
  it("filters a long list and picks the highlighted match with Enter", async () => {
    const source = variants(500);
    const { getByRole, findByRole, getAllByRole } = render(VisualizerVariantPicker, {
      variants: source,
    });
    await fireEvent.click(getByRole("button", { name: "preset 0" }));

    const filter = await findByRole("combobox");
    expect(getAllByRole("row").length).toBeLessThan(30);

    await fireEvent.input(filter, { target: { value: "preset 49" } });
    expect(getAllByRole("row")[0]).toHaveTextContent("preset 49");
    await fireEvent.keyDown(filter, { key: "ArrowDown" });
    await fireEvent.keyDown(filter, { key: "Enter" });
    expect(source.select).toHaveBeenCalledWith("preset 490.milk");
  });

  it("says when nothing matches", async () => {
    const { getByRole, findByRole, findByText } = render(VisualizerVariantPicker, {
      variants: variants(3),
    });
    await fireEvent.click(getByRole("button", { name: "preset 0" }));
    await fireEvent.input(await findByRole("combobox"), { target: { value: "zzz" } });
    expect(await findByText("No presets match")).toBeInTheDocument();
  });

  it("shows a preset's name apart from its folders, and filters on both", async () => {
    const file = "pack/Drawing/Trails/geiss - witchcraft.milk";
    const source = { ...variants(0), list: async () => [file], selected: () => file };
    const { getByRole, findByRole, getAllByRole, getByText } = render(VisualizerVariantPicker, {
      variants: source,
    });
    await fireEvent.click(getByRole("button", { name: "geiss - witchcraft" }));

    await fireEvent.input(await findByRole("combobox"), { target: { value: "trails" } });
    expect(getAllByRole("row")).toHaveLength(1);
    expect(getByText("pack/Drawing/Trails")).toBeInTheDocument();
  });

  it("crosses out a preset that failed", async () => {
    const source = { ...variants(2), failed: (name: string) => name === "preset 1.milk" };
    const { getByRole, findByRole, getByText } = render(VisualizerVariantPicker, {
      variants: source,
    });
    await fireEvent.click(getByRole("button", { name: "preset 0" }));
    await findByRole("combobox");

    expect(getByRole("img", { name: "Couldn't be played when last tried" })).toBeInTheDocument();
    expect(getByText("preset 1")).toHaveClass("line-through");
  });

  it("shows a palette icon only on themed presets unless they failed", async () => {
    const source = {
      ...variants(3),
      themed: (name: string) => name === "preset 0.milk" || name === "preset 2.milk",
      failed: (name: string) => name === "preset 2.milk",
    };
    const { getByRole, findByRole, getAllByRole } = render(VisualizerVariantPicker, {
      variants: source,
    });
    await fireEvent.click(getByRole("button", { name: "preset 0" }));
    await findByRole("combobox");

    expect(getAllByRole("img", { name: "Adapts to your Luminous theme" })).toHaveLength(1);
    expect(getAllByRole("img", { name: "Couldn't be played when last tried" })).toHaveLength(1);
  });

  it("lists pinned presets first, in folder order, and opens on them", async () => {
    const source = {
      ...variants(20),
      selected: () => "preset 9.milk",
      pinned: () => new Set(["preset 12.milk", "preset 3.milk", "gone.milk"]),
    };
    const { getByRole, findByRole, getAllByRole } = render(VisualizerVariantPicker, {
      variants: source,
    });
    await fireEvent.click(getByRole("button", { name: "preset 9" }));
    const filter = await findByRole("combobox");

    const rows = () => getAllByRole("row").map((r) => r.textContent?.trim());
    expect(rows().slice(0, 3)).toEqual(["preset 3", "preset 12", "preset 0"]);
    expect(filter).toHaveAttribute("aria-activedescendant", "variant-picker-0");

    await fireEvent.input(filter, { target: { value: "preset 1" } });
    expect(rows().slice(0, 2)).toEqual(["preset 12", "preset 1"]);
  });

  it("pins with the button and with Ctrl+Enter, without picking", async () => {
    const source = { ...variants(3), pinned: () => new Set(["preset 2.milk"]) };
    const { getByRole, findByRole } = render(VisualizerVariantPicker, { variants: source });
    await fireEvent.click(getByRole("button", { name: "preset 0" }));
    const filter = await findByRole("combobox");

    // A press must not move focus off the filter box, which handles the keys.
    const unpin = getByRole("button", { name: "Unpin preset 2" });
    expect(await fireEvent.mouseDown(unpin)).toBe(false);
    await fireEvent.click(unpin);
    expect(source.setPinned).toHaveBeenLastCalledWith("preset 2.milk", false);
    await fireEvent.click(getByRole("button", { name: "Pin preset 1" }));
    expect(source.setPinned).toHaveBeenLastCalledWith("preset 1.milk", true);

    await fireEvent.keyDown(filter, { key: "ArrowDown" });
    await fireEvent.keyDown(filter, { key: "Enter", ctrlKey: true });
    expect(source.setPinned).toHaveBeenLastCalledWith("preset 0.milk", true);
    expect(source.select).not.toHaveBeenCalled();
  });
});
