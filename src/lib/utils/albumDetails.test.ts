import { describe, it, expect, vi, beforeEach } from "vitest";
import { collectionStore } from "../stores/collection.svelte";
import { toastStore } from "../stores/toast.svelte";
import { refreshAlbumMetadata } from "./albumDetails";

describe("refreshAlbumMetadata", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it("reports failures through toastStore.error when notifications are enabled", async () => {
    vi.spyOn(collectionStore, "rescanSongs").mockRejectedValue(new Error("io error"));
    const toastErrorSpy = vi.spyOn(toastStore, "error");
    vi.spyOn(console, "error").mockImplementation(() => {});

    const ok = await refreshAlbumMetadata([1, 2]);

    expect(ok).toBe(false);
    expect(toastErrorSpy).toHaveBeenCalledWith(
      "Couldn't refresh album details. Check your connection, then try again.",
      "io error",
      undefined,
    );
  });

  it("does not show an error toast when shouldNotify returns false", async () => {
    vi.spyOn(collectionStore, "rescanSongs").mockRejectedValue(new Error("io error"));
    const toastErrorSpy = vi.spyOn(toastStore, "error");
    vi.spyOn(console, "error").mockImplementation(() => {});

    const ok = await refreshAlbumMetadata([1, 2], { shouldNotify: () => false });

    expect(ok).toBe(false);
    expect(toastErrorSpy).not.toHaveBeenCalled();
  });
});
