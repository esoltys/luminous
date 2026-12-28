import { beforeEach, describe, expect, it, vi } from "vitest";

const listeners = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: (event: { payload: unknown }) => void) => {
    listeners.set(name, cb);
    return () => listeners.delete(name);
  }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { toastStore } from "../stores/toast.svelte";
import { watchSettingsFileProblems } from "./settingsFileProblems";

const damaged = { path: "C:\\data\\settings\\views.json", line: 3, message: "expected `,`" };

describe("watchSettingsFileProblems", () => {
  beforeEach(() => {
    listeners.clear();
    toastStore.messages = [];
  });

  it("names the file and line, once per problem", async () => {
    vi.mocked(invoke).mockResolvedValue([damaged]);

    watchSettingsFileProblems();
    await vi.waitFor(() => expect(toastStore.messages).toHaveLength(1));
    listeners.get("settings-file-problems")?.({ payload: [damaged] });

    expect(toastStore.messages).toHaveLength(1);
    expect(toastStore.messages[0].text).toContain("views.json (line 3)");
  });
});
