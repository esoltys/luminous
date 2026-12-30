import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";

vi.mock("@tauri-apps/api/app", () => ({ getVersion: vi.fn() }));

import { ipcFixture } from "../testing/tauriFixtures";
import { announceUpgrade } from "../utils/announceUpgrade";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { updateModalStore } from "../stores/updateModal.svelte";

/** Runs the start-up announcement against the given saved settings. */
async function start(settings: Record<string, string>) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) =>
    cmd === "get_all_app_settings" ? settings : (ipcFixture(cmd, args) ?? null),
  );
  await announceUpgrade();
}

const savedVersion = ["set_app_setting", { key: "launched_version", value: "2.0.0" }] as const;

describe("announceUpgrade", () => {
  const showForVersion = vi.spyOn(updateModalStore, "showForVersion").mockResolvedValue();

  beforeEach(() => {
    vi.clearAllMocks();
    appSettingsStore.resetForTest();
    vi.mocked(getVersion).mockResolvedValue("2.0.0");
  });

  it("records the version and shows what's new after an upgrade", async () => {
    await start({ launched_version: "1.0.0" });

    expect(invoke).toHaveBeenCalledWith(...savedVersion);
    expect(showForVersion).toHaveBeenCalledWith("2.0.0", expect.any(String));
  });

  it("only records the version on first run", async () => {
    await start({});

    expect(invoke).toHaveBeenCalledWith(...savedVersion);
    expect(showForVersion).not.toHaveBeenCalled();
  });

  it("does nothing when loading app settings fails", async () => {
    const errSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_all_app_settings") throw new Error("db unavailable");
      return ipcFixture(cmd, args) ?? null;
    });

    await announceUpgrade();

    expect(invoke).not.toHaveBeenCalledWith("set_app_setting", expect.anything());
    expect(showForVersion).not.toHaveBeenCalled();
    errSpy.mockRestore();
  });
});
