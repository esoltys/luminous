import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ArtistImageRetrievalResult } from "../types";

const {
  retrieveArtistImageMock,
  startTaskMock,
  completeTaskMock,
  cancelTaskMock,
  failTaskMock,
  mockCollectionStore,
} = vi.hoisted(() => {
  const retrieveArtistImageMock = vi.fn();
  return {
    retrieveArtistImageMock,
    startTaskMock: vi.fn(),
    completeTaskMock: vi.fn(),
    cancelTaskMock: vi.fn(),
    failTaskMock: vi.fn(),
    mockCollectionStore: {
      retrieveArtistImage: retrieveArtistImageMock,
      pendingSidecarOverwrite: null as { artistName: string; files: string[] } | null,
    },
  };
});

vi.mock("../stores/prefs.svelte", () => ({
  prefs: {
    onlineEnabled: true,
    fanartFetchPhoto: true,
    fanartFetchLogo: true,
    fanartFetchBackground: true,
  },
}));

vi.mock("../stores/collection.svelte", () => ({
  collectionStore: mockCollectionStore,
}));

vi.mock("../stores/tasks.svelte", () => ({
  tasksStore: {
    startTask: startTaskMock,
    completeTask: completeTaskMock,
    cancelTask: cancelTaskMock,
    failTask: failTaskMock,
  },
}));

import { retrieveArtistImageTask } from "./artistDetails";

function makeResult(
  overrides: Partial<ArtistImageRetrievalResult> = {},
): ArtistImageRetrievalResult {
  return {
    uri: null,
    source: null,
    logo_uri: null,
    background_uri: null,
    profile: {
      artist_key: "Madison Beer",
      musicbrainz_artist_id: "mbid-1",
      bio: null,
      image_fetched: true,
      logo_fetched: false,
      background_fetched: false,
      tags: [],
      social_links: [],
    },
    ...overrides,
  };
}

describe("retrieveArtistImageTask", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockCollectionStore.pendingSidecarOverwrite = null;
  });

  it("cancels the task and queues confirmation when local sidecars conflict", async () => {
    retrieveArtistImageMock.mockResolvedValueOnce(
      makeResult({ conflicting_sidecars: ["artist.jpg", "logo.png"] }),
    );

    await retrieveArtistImageTask("Madison Beer");

    expect(retrieveArtistImageMock).toHaveBeenCalledWith("Madison Beer", {
      overwriteSidecars: undefined,
    });
    expect(cancelTaskMock).toHaveBeenCalledTimes(1);
    expect(completeTaskMock).not.toHaveBeenCalled();
    expect(failTaskMock).not.toHaveBeenCalled();
    expect(mockCollectionStore.pendingSidecarOverwrite).toEqual({
      artistName: "Madison Beer",
      files: ["artist.jpg", "logo.png"],
    });
  });

  it("forwards overwriteSidecars and completes the task when confirmed", async () => {
    retrieveArtistImageMock.mockResolvedValueOnce(
      makeResult({ uri: "luminous-art://local.jpg", source: "fanart" }),
    );

    await retrieveArtistImageTask("Madison Beer", { overwriteSidecars: true });

    expect(retrieveArtistImageMock).toHaveBeenCalledWith("Madison Beer", {
      overwriteSidecars: true,
    });
    expect(cancelTaskMock).not.toHaveBeenCalled();
    expect(completeTaskMock).toHaveBeenCalledTimes(1);
    expect(mockCollectionStore.pendingSidecarOverwrite).toBeNull();
  });
});
