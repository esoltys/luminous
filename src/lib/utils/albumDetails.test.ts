import { describe, it, expect, vi, beforeEach } from "vitest";
import { collectionStore } from "../stores/collection.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { toastStore } from "../stores/toast.svelte";
import { refreshAlbumMetadata, retrieveAlbumDetailsTask } from "./albumDetails";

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
      "Couldn't refresh the album.",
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

describe("retrieveAlbumDetailsTask", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.spyOn(console, "error").mockImplementation(() => {});
    toastStore.messages = [];
    tasksStore.tasks = [];
  });

  it("reports a MusicBrainz outage as an ordinary notification, not a failed task", async () => {
    vi.spyOn(collectionStore, "retrieveAlbumDetails").mockRejectedValue(
      '{"code":"musicBrainzUnavailable"}',
    );

    await retrieveAlbumDetailsTask("Abbey Road", null);

    expect(tasksStore.tasks).toEqual([]);
    expect(toastStore.messages).toMatchObject([
      {
        type: "tasks",
        variant: "info",
        text: "MusicBrainz is unavailable right now. Try again later.",
        autoDismisses: true,
      },
    ]);
  });

  it("keeps any other failure as a failed task", async () => {
    vi.spyOn(collectionStore, "retrieveAlbumDetails").mockRejectedValue("database is locked");

    await retrieveAlbumDetailsTask("Abbey Road", null);

    expect(tasksStore.tasks).toMatchObject([
      { status: "failed", error: "Couldn't retrieve the album information." },
    ]);
  });
});
