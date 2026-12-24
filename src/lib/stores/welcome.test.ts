import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { welcomeStore } from "./welcome.svelte";
import { resetFirstRunSkippedForTests } from "../utils/firstRunSkipped";

describe("WelcomeStore", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetFirstRunSkippedForTests();
    welcomeStore.hasSeen = false;
    welcomeStore.initialized = false;
  });

  it("loads seen state from the backend on init", async () => {
    vi.mocked(invoke).mockImplementationOnce(async (cmd) => {
      if (cmd === "get_all_app_settings") return { welcome_seen: "true" };
      return null;
    });

    await welcomeStore.init();

    expect(welcomeStore.hasSeen).toBe(true);
    expect(welcomeStore.initialized).toBe(true);
    expect(invoke).toHaveBeenCalledWith("get_all_app_settings");
  });

  it("defaults to not seen when the backend has no flag", async () => {
    vi.mocked(invoke).mockImplementationOnce(async (cmd) => {
      if (cmd === "get_all_app_settings") return {};
      return null;
    });

    await welcomeStore.init();

    expect(welcomeStore.hasSeen).toBe(false);
  });

  it("fails open (marks seen) if the backend call throws", async () => {
    vi.mocked(invoke).mockImplementationOnce(async () => {
      throw new Error("no backend");
    });

    await welcomeStore.init();

    expect(welcomeStore.hasSeen).toBe(true);
    expect(welcomeStore.initialized).toBe(true);
  });

  it("hides the welcome for the session, recording nothing, when first run is skipped", async () => {
    const original = vi.mocked(invoke).getMockImplementation();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "first_run_skipped") return true;
      if (cmd === "get_all_app_settings") return {};
      return null;
    });

    await welcomeStore.init();
    const writes = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "set_app_setting");
    vi.mocked(invoke).mockImplementation(original!);

    expect(welcomeStore.hasSeen).toBe(true);
    expect(welcomeStore.initialized).toBe(true);
    expect(writes).toEqual([]);
  });

  it("markSeen() persists the flag exactly once", () => {
    welcomeStore.markSeen();
    expect(welcomeStore.hasSeen).toBe(true);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", { key: "welcome_seen", value: "true" });

    vi.mocked(invoke).mockClear();
    welcomeStore.markSeen();
    expect(invoke).not.toHaveBeenCalled();
  });
});
