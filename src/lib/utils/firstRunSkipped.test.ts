import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { firstRunSkipped, resetFirstRunSkippedForTests } from "./firstRunSkipped";

describe("firstRunSkipped", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetFirstRunSkippedForTests();
  });

  it("returns the backend's answer and asks only once", async () => {
    vi.mocked(invoke).mockResolvedValue(true);
    expect(await firstRunSkipped()).toBe(true);
    expect(await firstRunSkipped()).toBe(true);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("first_run_skipped");
  });

  it("is false when the backend says so or can't answer", async () => {
    vi.mocked(invoke).mockResolvedValueOnce(false);
    expect(await firstRunSkipped()).toBe(false);
    resetFirstRunSkippedForTests();
    vi.mocked(invoke).mockRejectedValueOnce(new Error("no backend"));
    expect(await firstRunSkipped()).toBe(false);
  });
});
