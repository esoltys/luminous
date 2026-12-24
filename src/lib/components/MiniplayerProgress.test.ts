import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import MiniplayerProgress from "./MiniplayerProgress.svelte";

const SECOND = 1_000_000_000;

function fillWidth(position: number, length: number | undefined) {
  const { queryByTestId, unmount } = render(MiniplayerProgress, {
    positionNanosec: position,
    lengthNanosec: length,
  });
  const width = queryByTestId("miniplayer-progress-fill")?.style.width;
  unmount();
  return width;
}

describe("MiniplayerProgress (#3222)", () => {
  it("fills in proportion to the position", () => {
    expect(fillWidth(60 * SECOND, 240 * SECOND)).toBe("25%");
  });

  it("clamps a position outside the song", () => {
    expect(fillWidth(-5 * SECOND, 240 * SECOND)).toBe("0%");
    expect(fillWidth(300 * SECOND, 240 * SECOND)).toBe("100%");
  });

  it("draws nothing when there is no length to measure against", () => {
    expect(fillWidth(10 * SECOND, undefined)).toBeUndefined();
    expect(fillWidth(10 * SECOND, 0)).toBeUndefined();
  });

  it("is decorative and not interactive", () => {
    const { getByTestId } = render(MiniplayerProgress, {
      positionNanosec: SECOND,
      lengthNanosec: 10 * SECOND,
    });
    const strip = getByTestId("miniplayer-progress");
    expect(strip).toHaveAttribute("aria-hidden", "true");
    expect(strip).toHaveClass("pointer-events-none");
  });

  it("anchors the fill to the inline start so it mirrors in right-to-left", () => {
    const { getByTestId } = render(MiniplayerProgress, {
      positionNanosec: SECOND,
      lengthNanosec: 10 * SECOND,
    });
    expect(getByTestId("miniplayer-progress-fill")).toHaveClass("start-0");
  });
});
