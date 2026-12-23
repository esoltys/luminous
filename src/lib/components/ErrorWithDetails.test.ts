import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/svelte";
import ErrorWithDetails from "./ErrorWithDetails.svelte";

describe("ErrorWithDetails", () => {
  it("keeps the raw text behind Show details", async () => {
    render(ErrorWithDetails, { failed: "Couldn't update.", error: "connection refused" });
    expect(screen.queryByText("connection refused")).toBeNull();

    await fireEvent.click(screen.getByRole("button", { name: "Show details" }));

    expect(screen.getByText("connection refused")).toBeTruthy();
  });

  it("words an expected failure without offering details", () => {
    render(ErrorWithDetails, { failed: "Couldn't update.", error: '{"code":"offline"}' });
    expect(screen.getByText(/Luminous is offline/)).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
