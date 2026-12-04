import { describe, expect, it, vi } from "vitest";
import { centerInScroller } from "./scrollCenter";

/** Lays out a scroll container and one child by hand, since jsdom does no layout. */
function layout(opts: { containerTop: number; clientHeight: number; scrollTop: number }) {
  const container = document.createElement("div");
  const el = document.createElement("p");
  container.appendChild(el);
  container.getBoundingClientRect = () => ({ top: opts.containerTop }) as DOMRect;
  Object.defineProperty(container, "clientHeight", { value: opts.clientHeight });
  Object.defineProperty(container, "clientTop", { value: 0 });
  container.scrollTop = opts.scrollTop;
  const scrollTo = vi.fn();
  container.scrollTo = scrollTo as typeof container.scrollTo;
  return { container, el, scrollTo };
}

describe("centerInScroller", () => {
  it("scrolls the container so the element's middle meets the container's middle", () => {
    const { container, el, scrollTo } = layout({
      containerTop: 100,
      clientHeight: 400,
      scrollTop: 50,
    });
    // 600px below the container's top edge on screen, 40px tall: its middle is at
    // 620 + 50 = 670 in content coordinates, so the container's middle (200) lands there at 470.
    el.getBoundingClientRect = () => ({ top: 700, height: 40 }) as DOMRect;

    centerInScroller(container, el, "smooth");

    expect(scrollTo).toHaveBeenCalledWith({ top: 470, behavior: "smooth" });
  });

  it("scrolls only the container, never an ancestor or the document (#2600)", () => {
    const { container, el } = layout({ containerTop: 0, clientHeight: 100, scrollTop: 0 });
    el.getBoundingClientRect = () => ({ top: 500, height: 20 }) as DOMRect;
    const intoView = vi.fn();
    el.scrollIntoView = intoView;
    const windowScroll = vi.spyOn(window, "scrollTo").mockImplementation(() => {});

    centerInScroller(container, el);

    expect(intoView).not.toHaveBeenCalled();
    expect(windowScroll).not.toHaveBeenCalled();
    windowScroll.mockRestore();
  });
});
