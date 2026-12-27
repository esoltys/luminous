import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import AppLogo from "./AppLogo.svelte";
import { supporterContentStore } from "../stores/supporterContent.svelte";
import { navigationStore } from "../stores/navigation.svelte";

describe("AppLogo.svelte (#2472)", () => {
  it("shows the static app icon and opens Supporting Luminous when clicked", async () => {
    const openSupport = vi.spyOn(navigationStore, "openSupport").mockImplementation(() => {});
    const { container, getByRole } = render(AppLogo);

    expect(container.querySelector("img")?.getAttribute("src")).toBe("app-icon.svg");
    await fireEvent.click(getByRole("button", { name: /^Supporting Luminous/ }));

    expect(openSupport).toHaveBeenCalledOnce();
    openSupport.mockRestore();
  });

  it("says there is something new in its name, beside the dot", async () => {
    supporterContentStore.reset();
    const { container, findByRole } = render(AppLogo);

    expect(await findByRole("button", { name: "Supporting Luminous (new)" })).toBeInTheDocument();
    expect(container.querySelector("[data-new-marker]")).toBeInTheDocument();
  });
});
