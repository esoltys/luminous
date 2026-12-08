import "@testing-library/jest-dom";
import { describe, it, expect, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { MusicNotesIcon } from "phosphor-svelte";
import SearchEmptyState from "./SearchEmptyState.svelte";

describe("SearchEmptyState.svelte", () => {
  it("renders query hint inside EmptyState card and fires onReset", async () => {
    const onReset = vi.fn();
    const { getByRole, getByText, container } = render(SearchEmptyState, {
      props: {
        icon: MusicNotesIcon,
        title: "No songs found",
        matchQueryText: "No tracks match",
        query: "opeth",
        onReset,
      },
    });

    expect(getByRole("heading", { name: "No songs found" })).toBeInTheDocument();
    expect(getByText(/No tracks match/)).toBeInTheDocument();
    expect(getByText("opeth").tagName).toBe("CODE");
    expect(container.firstElementChild).toHaveClass("border-dashed");

    await fireEvent.click(getByRole("button"));
    expect(onReset).toHaveBeenCalledTimes(1);
  });
});
