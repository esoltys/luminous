import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ProvenanceStore } from "./provenance.svelte";
import { tasksStore } from "./tasks.svelte";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

describe("ProvenanceStore", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("loads cached provenance verdicts on initialization", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_provenance_verdicts") {
        return { "42": "authentic", "101": "suspected_lossy" };
      }
      return null;
    });

    const store = new ProvenanceStore();
    await store.init();

    expect(store.isVerified(42)).toBe(true);
    expect(store.getVerdict(42)).toBe("authentic");
    expect(store.getVerdict(101)).toBe("suspected_lossy");
    expect(store.isVerified(999)).toBe(false);
  });

  it("load fetches full details once and later results arrive by event", async () => {
    const first = {
      song_id: 7,
      verdict: "authentic",
      cutoff_hz: 21_000,
      description: "",
      is_stale: false,
      analyzed_at: 1,
    };
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_song_provenance") return first;
      return {};
    });
    let handler: ((e: { payload: unknown }) => void) | undefined;
    vi.mocked(listen).mockImplementation(async (name, cb) => {
      if (name === "song-provenance-changed") handler = cb as typeof handler;
      return () => {};
    });

    const store = new ProvenanceStore();
    await store.init();
    await store.load(7);
    await store.load(7);

    const fetches = vi.mocked(invoke).mock.calls.filter(([c]) => c === "get_song_provenance");
    expect(fetches).toHaveLength(1);
    expect(store.getDetails(7)?.cutoff_hz).toBe(21_000);

    handler?.({ payload: { ...first, verdict: "suspected_lossy", cutoff_hz: 16_000 } });
    expect(store.getDetails(7)?.verdict).toBe("suspected_lossy");
    expect(store.getVerdict(7)).toBe("suspected_lossy");
  });

  it("load leaves a never-analyzed song absent", async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const store = new ProvenanceStore();
    await store.load(8);
    expect(store.getDetails(8)).toBeUndefined();
  });

  it("verifySongs starts task progress notification and completes with age out", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "analyze_songs_provenance") {
        return 3;
      }
      return null;
    });

    const startSpy = vi.spyOn(tasksStore, "startTask");
    const completeSpy = vi.spyOn(tasksStore, "completeTask");

    const store = new ProvenanceStore();
    await store.verifySongs([1, 2, 3], "Test Album");

    expect(startSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        total: 3,
        contextName: "Test Album",
      }),
    );

    expect(completeSpy).toHaveBeenCalledWith(
      expect.stringContaining("provenance-"),
      "Audio authenticity verification complete",
      4000,
    );
  });
});
