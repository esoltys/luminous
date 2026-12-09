import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import ControlledStory from "./ControlledStory.svelte";
import * as storyArgs from "./storyArgs";

function renderControlledStory(
  initialArgs: { value: string; label?: string },
  context = { id: "primitives-segmentedtoggle--first-option" },
) {
  const children = createRawSnippet(
    (
      getArgs: () => { value: string; label?: string },
      getSet: () => (patch: Partial<{ value: string }>) => void,
    ) => ({
      render: () => `<button type="button" data-testid="btn"></button>`,
      setup: (el: Element) => {
        const update = () => {
          el.textContent = getArgs().value;
        };
        update();
        $effect(update);
        const onClick = () => getSet()({ value: "album" });
        el.addEventListener("click", onClick);
        return () => el.removeEventListener("click", onClick);
      },
    }),
  );

  return render(ControlledStory, {
    props: {
      args: initialArgs,
      context,
      children: children as never,
    },
  });
}

describe("ControlledStory", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("updates local state immediately even when parent args never re-render, and forwards updateArgs", async () => {
    const spy = vi.spyOn(storyArgs, "updateArgs").mockImplementation(() => {});
    renderControlledStory({ value: "track" });

    const btn = screen.getByTestId("btn");
    expect(btn.textContent).toBe("track");

    await fireEvent.click(btn);
    expect(btn.textContent).toBe("album");
    expect(spy).toHaveBeenCalledWith(
      { id: "primitives-segmentedtoggle--first-option" },
      { value: "album" },
    );
  });

  it("clears the local override when external args update from Controls", async () => {
    vi.spyOn(storyArgs, "updateArgs").mockImplementation(() => {});
    const { rerender } = renderControlledStory({ value: "track" });

    const btn = screen.getByTestId("btn");
    await fireEvent.click(btn);
    expect(btn.textContent).toBe("album");

    await rerender({ args: { value: "reset" } });
    expect(btn.textContent).toBe("reset");
  });
});
