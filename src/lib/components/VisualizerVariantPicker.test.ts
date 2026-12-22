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
    expect(getAllByRole("option").length).toBeLessThan(30);

    await fireEvent.input(filter, { target: { value: "preset 49" } });
    expect(getAllByRole("option")[0]).toHaveTextContent("preset 49");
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
    expect(getAllByRole("option")).toHaveLength(1);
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
});
