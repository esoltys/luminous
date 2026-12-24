import "@testing-library/jest-dom";
import { describe, it, expect } from "vitest";
import { render } from "@testing-library/svelte";
import MiniplayerProgress from "./MiniplayerProgress.svelte";
import { sampleSong } from "../testing/storyData";

const SECOND = 1_000_000_000;

function song(lengthNanosec: number, isLive = false) {
  return { ...sampleSong, length_nanosec: lengthNanosec, isLive };
}

function fillWidth(position: number, subject: typeof sampleSong | undefined) {
  const { queryByTestId, unmount } = render(MiniplayerProgress, {
    song: subject,
    positionNanosec: position,
  });
  const width = queryByTestId("miniplayer-progress-fill")?.style.width;
  unmount();
  return width;
}

describe("MiniplayerProgress (#3222)", () => {
  it("fills in proportion to the position", () => {
    expect(fillWidth(60 * SECOND, song(240 * SECOND))).toBe("25%");
  });

  it("clamps a position outside the song", () => {
    expect(fillWidth(-5 * SECOND, song(240 * SECOND))).toBe("0%");
    expect(fillWidth(300 * SECOND, song(240 * SECOND))).toBe("100%");
  });

  it("draws nothing without a song, a length, or for live streams", () => {
    expect(fillWidth(10 * SECOND, undefined)).toBeUndefined();
    expect(fillWidth(10 * SECOND, song(0))).toBeUndefined();
    expect(fillWidth(10 * SECOND, song(240 * SECOND, true))).toBeUndefined();
  });

  it("is decorative and not interactive", () => {
    const { getByTestId } = render(MiniplayerProgress, {
      song: song(10 * SECOND),
      positionNanosec: SECOND,
    });
    const strip = getByTestId("miniplayer-progress");
    expect(strip).toHaveAttribute("aria-hidden", "true");
    expect(strip).toHaveClass("pointer-events-none");
  });

  it("anchors the fill to the inline start so it mirrors in right-to-left", () => {
    const { getByTestId } = render(MiniplayerProgress, {
      song: song(10 * SECOND),
      positionNanosec: SECOND,
    });
    expect(getByTestId("miniplayer-progress-fill")).toHaveClass("start-0");
  });

  it("appears at the right place when a streamed song's length becomes known partway (#3222)", async () => {
    const { queryByTestId, rerender } = render(MiniplayerProgress, {
      song: { ...sampleSong, source: "one_drive", length_nanosec: undefined },
      positionNanosec: 90 * SECOND,
    });
    expect(queryByTestId("miniplayer-progress")).toBeNull();

    await rerender({ song: song(180 * SECOND), positionNanosec: 90 * SECOND });
    expect(queryByTestId("miniplayer-progress-fill")?.style.width).toBe("50%");
  });
});
