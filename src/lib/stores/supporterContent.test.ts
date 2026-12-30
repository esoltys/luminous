import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { supporterContentStore as store } from "./supporterContent.svelte";
import { SUPPORT_EXTRAS } from "../support/catalog";
import { addonsStore } from "./addons.svelte";
import { appSettingsStore } from "./appSettings.svelte";

const EXTRAS_SEEN = SUPPORT_EXTRAS.map((extra) => extra.id).join(",");
import { ipcFixture } from "../testing/tauriFixtures";

let saved: string | undefined;

function ownMothman(version: string) {
  addonsStore.applyEvent({ id: "mothman", state: "owned" });
  addonsStore.themes.mothman = { version } as (typeof addonsStore.themes)[string];
}

beforeEach(() => {
  saved = undefined;
  appSettingsStore.resetForTest();
  store.reset();
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === "get_all_app_settings")
      return saved === undefined ? {} : { supporter_content_seen: saved };
    if (cmd === "set_app_setting") saved = (args as { value: string }).value;
    return ipcFixture(cmd, args as never) ?? null;
  });
});

afterEach(() => {
  addonsStore.statuses = {};
  delete addonsStore.themes.mothman;
});

describe("supporterContentStore", () => {
  it("shows nothing before the saved answer is in", () => {
    expect(store.hasNew).toBe(false);
  });

  it("marks the view and support extras for everyone until opened, add-ons or not", async () => {
    await store.load();
    expect(store.hasNew).toBe(true);
    store.markSeen();
    expect(store.hasNew).toBe(false);
    expect(saved).toBe(`view,${EXTRAS_SEEN}`);
  });

  it("comes back when a new support extra is not yet seen", async () => {
    saved = `view,${SUPPORT_EXTRAS[0].id}`;
    await store.load();
    expect(store.hasNew).toBe(true);
    store.markSeen();
    expect(store.hasNew).toBe(false);
    expect(saved).toBe(`view,${EXTRAS_SEEN}`);
  });

  it("comes back for an add-on that wasn't there before", async () => {
    saved = `view,${EXTRAS_SEEN}`;
    await store.load();
    addonsStore.applyEvent({ id: "mothman", state: "unowned" });
    expect(store.hasNew).toBe(true);
    store.markSeen();
    expect(store.hasNew).toBe(false);
  });

  it("does not count the version of an add-on just bought", async () => {
    saved = `view,${EXTRAS_SEEN},mothman`;
    await store.load();
    ownMothman("1.0.0");
    expect(store.hasNew).toBe(false);
    store.recordFirstVersions();
    expect(saved).toBe(`view,${EXTRAS_SEEN},mothman,mothman@1.0.0`);
  });

  it("comes back for a new version of an owned add-on, until seen", async () => {
    saved = `view,${EXTRAS_SEEN},mothman,mothman@1.0.0`;
    await store.load();
    ownMothman("1.1.0");
    store.recordFirstVersions();
    expect(store.hasNew).toBe(true);
    store.markSeen();
    expect(store.hasNew).toBe(false);
    expect(saved).toBe(`view,${EXTRAS_SEEN},mothman,mothman@1.1.0`);
  });

  it("keeps hasNew false when loading app settings fails", async () => {
    const errSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_all_app_settings") throw new Error("db unavailable");
      return ipcFixture(cmd, args as never) ?? null;
    });
    await store.load();
    expect(store.hasNew).toBe(false);
    errSpy.mockRestore();
  });
});
