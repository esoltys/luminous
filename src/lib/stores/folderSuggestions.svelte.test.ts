import { describe, it, expect, vi, beforeEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { folderSuggestionsStore } from "./folderSuggestions.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

describe("folderSuggestionsStore", () => {
  const unlisten = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(listen).mockResolvedValue(unlisten);
    vi.mocked(invoke).mockResolvedValue(false);
  });

  it("reads the flag on start and again on the backend's change event", async () => {
    folderSuggestionsStore.start();
    await vi.waitFor(() => expect(folderSuggestionsStore.enabled).toBe(true));

    vi.mocked(invoke).mockResolvedValue(true);
    const onChange = vi.mocked(listen).mock.calls[0][1] as () => void;
    onChange();
    await vi.waitFor(() => expect(folderSuggestionsStore.enabled).toBe(false));
  });

  it("does not assume a write landed", async () => {
    folderSuggestionsStore.start();
    await vi.waitFor(() => expect(folderSuggestionsStore.enabled).toBe(true));

    folderSuggestionsStore.setEnabled(false);

    expect(invoke).toHaveBeenCalledWith("set_library_folder_suggestions_hidden", { hidden: true });
    expect(folderSuggestionsStore.enabled).toBe(true);
  });

  it("stops listening when the returned cleanup runs", async () => {
    const stop = folderSuggestionsStore.start();
    stop();
    await vi.waitFor(() => expect(unlisten).toHaveBeenCalledOnce());
  });
});
