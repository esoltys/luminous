import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";

vi.mock("@tauri-apps/api/app", () => ({ getVersion: vi.fn() }));

import { ipcFixture } from "../testing/tauriFixtures";
import { collectionStore } from "./collection.svelte";
import { updateModalStore } from "./updateModal.svelte";

/** Runs the store's start-up sequence against the given saved settings. */
async function start(settings: Record<string, string>) {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) =>
    cmd === "get_all_app_settings" ? settings : (ipcFixture(cmd, args) ?? null),
  );
  await (collectionStore as unknown as { init(): Promise<void> }).init();
}

const savedVersion = ["set_app_setting", { key: "launched_version", value: "2.0.0" }] as const;

describe("CollectionStore - new-version detection", () => {
  const showForVersion = vi.spyOn(updateModalStore, "showForVersion").mockResolvedValue();

  beforeEach(() => {
    vi.clearAllMocks();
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
});
