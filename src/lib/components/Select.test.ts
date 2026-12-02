import "@testing-library/jest-dom";
import { describe, it, expect, vi, afterEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import Select from "./Select.svelte";
import { i18n } from "../stores/i18n.svelte";
import { createRawSnippet } from "svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

describe("Select.svelte", () => {
  afterEach(async () => {
    await i18n.setLocale("en-CA");
  });

  it("renders select element with passed props and classes", () => {
    const handleChange = vi.fn();
    const children = createRawSnippet(() => ({
      render: () =>
        '<optgroup label="Opts"><option value="opt1">Option 1</option><option value="opt2">Option 2</option></optgroup>',
    }));

    const { getByRole } = render(Select, {
      props: {
        id: "test-select",
        value: "opt1",
        class: "rounded-full ps-3.5 pe-8",
        chevronPosition: "0.625rem",
        onchange: handleChange,
        children,
      },
    });

    const select = getByRole("combobox") as HTMLSelectElement;
    expect(select).toBeInTheDocument();
    expect(select.id).toBe("test-select");
    expect(select.value).toBe("opt1");
    expect(select.className).toContain("ps-3.5");
    expect(select.className).toContain("pe-8");
    expect(select.style.backgroundPosition).toContain("right");
  });

  it("moves the dropdown chevron to the left side in RTL locales", async () => {
    await i18n.setLocale("ar");
    const children = createRawSnippet(() => ({
      render: () => '<option value="opt1">Option 1</option>',
    }));

    const { getByRole } = render(Select, {
      props: {
        id: "rtl-select",
        value: "opt1",
        class: "rounded-full ps-3.5 pe-8",
        chevronPosition: "0.625rem",
        onchange: vi.fn(),
        children,
      },
    });

    const select = getByRole("combobox") as HTMLSelectElement;
    expect(select.style.backgroundPosition).toContain("left");
  });

  it("handles change events", async () => {
    const handleChange = vi.fn();
    const children = createRawSnippet(() => ({
      render: () =>
        '<optgroup label="Opts"><option value="opt1">Option 1</option><option value="opt2">Option 2</option></optgroup>',
    }));

    const { getByRole } = render(Select, {
      props: {
        id: "test-select",
        value: "opt1",
        class: "rounded-full ps-3.5 pe-8",
        onchange: handleChange,
        children,
      },
    });

    const select = getByRole("combobox") as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: "opt2" } });
    expect(handleChange).toHaveBeenCalledTimes(1);
    expect(select.value).toBe("opt2");
  });
});
