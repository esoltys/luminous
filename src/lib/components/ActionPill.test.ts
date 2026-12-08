import { describe, it, expect, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import ActionPill from "./ActionPill.svelte";

describe("ActionPill", () => {
  it("renders label, optional badge, and metadata", () => {
    const { getByText } = render(ActionPill, {
      props: {
        badge: "New Release",
        label: "Can We Please Have Fun",
        meta: "Nov 20, 2026",
      },
    });

    expect(getByText("New Release")).toBeTruthy();
    expect(getByText("Can We Please Have Fun")).toBeTruthy();
    expect(getByText(/Nov 20, 2026/)).toBeTruthy();
  });

  it("renders static text when onclick is omitted and no dismiss button when onDismiss is omitted", () => {
    const { queryByRole } = render(ActionPill, {
      props: { label: "Static notice" },
    });

    expect(queryByRole("button")).toBeNull();
  });

  it("invokes onclick and onDismiss callbacks", async () => {
    const onclick = vi.fn();
    const onDismiss = vi.fn();
    const { getByText, getByRole } = render(ActionPill, {
      props: {
        label: "Inferno",
        actionTitle: "Open release",
        dismissTitle: "Dismiss release",
        external: true,
        onclick,
        onDismiss,
      },
    });

    await fireEvent.click(getByText("Inferno"));
    expect(onclick).toHaveBeenCalledOnce();

    await fireEvent.click(getByRole("button", { name: "Dismiss release" }));
    expect(onDismiss).toHaveBeenCalledOnce();
  });
});
