import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createFeedToggle } from "./feedToggle";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

describe("createFeedToggle", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("counts each feed separately", () => {
    const spectrum = createFeedToggle("spectrum");
    const scope = createFeedToggle("scope");
    spectrum.acquire();
    scope.acquire();
    scope.release();
    vi.advanceTimersByTime(1000);

    expect(invoke).toHaveBeenCalledWith("set_visualizer_feed", { feed: "spectrum", enabled: true });
    expect(invoke).toHaveBeenCalledWith("set_visualizer_feed", { feed: "scope", enabled: true });
    expect(invoke).toHaveBeenCalledWith("set_visualizer_feed", { feed: "scope", enabled: false });
    expect(invoke).not.toHaveBeenCalledWith("set_visualizer_feed", {
      feed: "spectrum",
      enabled: false,
    });
  });
});
