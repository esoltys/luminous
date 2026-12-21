import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { rememberScroll } from "./scrollMemory";

function makeScrollableDiv(): HTMLDivElement {
  const div = document.createElement("div");
  // jsdom doesn't implement layout, so scrollTop is a plain writable property.
  Object.defineProperty(div, "scrollTop", {
    value: 0,
    writable: true,
  });
  return div;
}

describe("scrollMemory", () => {
  let rafSpy: ReturnType<typeof vi.spyOn>;

  beforeEach(() => {
    rafSpy = vi.spyOn(window, "requestAnimationFrame").mockImplementation((cb) => {
      cb(0);
      return 0;
    });
  });

  afterEach(() => {
    rafSpy.mockRestore();
  });

  it("restores a previously saved scrollTop for the same key", () => {
    const first = makeScrollableDiv();
    const detach1 = rememberScroll("collection:albums")(first);
    first.scrollTop = 250;
    first.dispatchEvent(new Event("scroll"));
    detach1?.();

    const second = makeScrollableDiv();
    rememberScroll("collection:albums")(second);
    expect(second.scrollTop).toBe(250);
  });

  it("defaults to 0 for a key that was never scrolled", () => {
    const div = makeScrollableDiv();
    rememberScroll("artist-detail:Radiohead")(div);
    expect(div.scrollTop).toBe(0);
  });

  it("re-attaches and restores under the new key when the attachment re-runs", () => {
    const div = makeScrollableDiv();
    let detach = rememberScroll("collection:albums")(div);
    div.scrollTop = 100;
    div.dispatchEvent(new Event("scroll"));

    detach?.();
    detach = rememberScroll("collection:artists")(div);
    expect(div.scrollTop).toBe(0);

    div.scrollTop = 40;
    div.dispatchEvent(new Event("scroll"));

    detach?.();
    detach = rememberScroll("collection:albums")(div);
    expect(div.scrollTop).toBe(100);

    detach?.();
    detach = rememberScroll("collection:artists")(div);
    expect(div.scrollTop).toBe(40);
  });

  it("ignores scroll events after a falsy key opts out", () => {
    const div = makeScrollableDiv();
    let detach = rememberScroll("home")(div);
    div.scrollTop = 300;
    div.dispatchEvent(new Event("scroll"));
    detach?.();
    detach = rememberScroll(null)(div);
    div.scrollTop = 999;
    div.dispatchEvent(new Event("scroll"));

    detach?.();
    rememberScroll("home")(div);
    expect(div.scrollTop).toBe(300);
  });
});
