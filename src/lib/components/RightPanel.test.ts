import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { prefs } from "../stores/prefs.svelte";
import RightPanel from "./RightPanel.svelte";
import { playerStore } from "../stores/player.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { contextStore } from "../stores/context.svelte";
import { inspectorStore } from "../stores/inspector.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { picardStore } from "../stores/picard.svelte";
import { tagEditorStore } from "../stores/tagEditor.svelte";
import * as picardUtils from "../utils/picard";
import { flushSync } from "svelte";
import type { Song } from "../types";

import { invoke } from "@tauri-apps/api/core";

const openExternalUrlMock = vi.fn();
vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: (url: string) => openExternalUrlMock(url),
}));

describe("RightPanel.svelte", () => {
  const mockSong: Song = {
    id: 42,
    source: "local_file",
    filetype: "FLAC",
    path: "/music/test.flac",
    title: "Test Track Title",
    artist: "Test Artist",
    album: "Test Album",
    album_artist: "Test Artist",
    composer: "Composer",
    genre: "Rock",
    track: 1,
    disc: 1,
    year: 2024,
    compilation: false,
    length_nanosec: 180_000_000_000,
    beginning_nanosec: 0,
    end_nanosec: 180_000_000_000,
    rating: 5,
    playcount: 10,
    skipcount: 0,
    art_embedded: false,
    art_unset: false,
    unavailable: false,
    loved: 0,
    is_instrumental: false,
    not_included: false,
    isLive: false,

    bpm_detected: false,

    key_detected: false,
  };

  beforeEach(() => {
    vi.clearAllMocks();
    // clearAllMocks keeps implementations; a test that stubs invoke must not leak into the next.
    vi.mocked(invoke).mockReset().mockResolvedValue(null);
    playerStore.state = "stopped";
    playerStore.currentSong = undefined;
    prefs.onlineEnabled = true;
    collectionStore.artistProfiles = {};
    collectionStore.albumProfiles = {};
    inspectorStore.clearAll();
    contextStore.clearAll();
  });

  it("renders Information content only without tab bar or Released/Genre/Composer rows", () => {
    playerStore.currentSong = mockSong;
    const { queryByRole, queryByText } = render(RightPanel);

    expect(queryByRole("button", { name: /^information$/i })).not.toBeInTheDocument();
    expect(queryByRole("button", { name: /^technical$/i })).not.toBeInTheDocument();
    expect(queryByText("Released")).not.toBeInTheDocument();
    expect(queryByText("Genre")).not.toBeInTheDocument();
    expect(queryByText("Composer")).not.toBeInTheDocument();
  });

  it("renders an unpin button while pinned and a pin button while unpinned", async () => {
    const onTogglePin = vi.fn();
    const pinned = render(RightPanel, { props: { pinned: true, onTogglePin } });
    await fireEvent.click(pinned.getByRole("button", { name: /unpin info sidebar/i }));
    expect(onTogglePin).toHaveBeenCalledTimes(1);
    pinned.unmount();

    const unpinned = render(RightPanel, { props: { pinned: false, onTogglePin } });
    expect(unpinned.getByRole("button", { name: /^pin info sidebar/i })).toBeInTheDocument();
  });

  it("omits the pin button when no onTogglePin is provided", () => {
    const { queryByRole } = render(RightPanel);
    expect(queryByRole("button", { name: /pin info sidebar/i })).toBeNull();
  });

  it("offers a way back to the viewed album while a selected song is described", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? [{ ...mockSong, id: 100 }] : null,
    );
    navigationStore.activeTab = "collection";
    navigationStore.selectedAlbumName = "Test Album";
    await vi.waitFor(() => expect(inspectorStore.isShowingViewed).toBe(true));
    inspectorStore.setSelection("table", { ...mockSong, id: 7 });
    flushSync();
    expect(inspectorStore.isShowingViewed).toBe(false);

    const { getByRole } = render(RightPanel);
    await fireEvent.click(getByRole("button", { name: /album info/i }));
    expect(inspectorStore.isShowingViewed).toBe(true);

    navigationStore.selectedAlbumName = null;
  });

  it("renders 'Not Playing' when no current song", () => {
    const { getByText } = render(RightPanel);
    expect(getByText(/nothing playing/i)).toBeInTheDocument();
  });

  it("never shows the ListenBrainz section", () => {
    playerStore.currentSong = {
      ...mockSong,
      musicbrainz_artist_id: "artist-uuid",
      musicbrainz_release_group_id: "4e8a42f9-d1be-469e-9ac9-ad72d0aa8c39",
      musicbrainz_recording_id: "recording-uuid",
    };
    const { queryByAltText } = render(RightPanel);

    expect(queryByAltText("ListenBrainz")).not.toBeInTheDocument();
  });

  it("renders the Wikipedia bio extract in a card whose title opens the Wikipedia link", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_song_context") {
        return {
          wikipedia_extract: "Test Wikipedia Bio Extract",
          wikipedia_page_url: "https://en.wikipedia.org/wiki/Test_Artist",
          critiquebrainz_rating: null,
          critiquebrainz_review_links: [],
        };
      }
      return null;
    });

    playerStore.currentSong = mockSong;
    const { findByText, findByRole } = render(RightPanel);

    const bioText = await findByText("Test Wikipedia Bio Extract");
    expect(bioText).toBeInTheDocument();
    expect(bioText.closest("details")).toBeNull();
    expect(bioText.closest("section")).not.toBeNull();

    const wikiButton = await findByRole("button", { name: "Wikipedia" });
    await fireEvent.click(wikiButton);
    expect(openExternalUrlMock).toHaveBeenCalledWith("https://en.wikipedia.org/wiki/Test_Artist");
  });

  it("renders an artist.md bio in a card whose title opens the file in the system editor", async () => {
    collectionStore.artistProfiles = {
      "test artist": {
        artist_key: "Test Artist",
        bio: "My local artist bio",
        social_links: [],
        tags: [],
      },
    } as never;

    playerStore.currentSong = mockSong;
    const { findByText, findByRole } = render(RightPanel);

    const bioText = await findByText("My local artist bio");
    expect(bioText.closest("section")).not.toBeNull();

    const headerButton = await findByRole("button", { name: "artist.md" });
    await fireEvent.click(headerButton);
    expect(invoke).toHaveBeenCalledWith("open_artist_bio_file", {
      artist: "Test Artist",
      currentContent: "My local artist bio",
    });
  });

  it("renders an album.md description in a card whose title opens the file in the system editor", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? [{ ...mockSong, id: 100 }] : null,
    );
    collectionStore.albumProfiles = {
      "test album": {
        album_key: "test album",
        description: "My local album notes",
        links: [],
      },
    } as never;

    navigationStore.activeTab = "collection";
    navigationStore.selectedAlbumName = "Test Album";
    try {
      await vi.waitFor(() => expect(inspectorStore.isShowingViewed).toBe(true));

      const { findByText, findByRole } = render(RightPanel);

      const bioText = await findByText("My local album notes");
      expect(bioText.closest("section")).not.toBeNull();

      const headerButton = await findByRole("button", { name: "album.md" });
      await fireEvent.click(headerButton);
      expect(invoke).toHaveBeenCalledWith("open_album_bio_file", {
        album: "Test Album",
        currentContent: "My local album notes",
      });
    } finally {
      navigationStore.selectedAlbumName = null;
    }
  });

  it("makes no online call and shows the empty state without an offline notice when offline (#2552)", async () => {
    prefs.onlineEnabled = false;
    playerStore.currentSong = mockSong;
    const { findByText, queryByText } = render(RightPanel);

    expect(await findByText("No details for this song yet")).toBeInTheDocument();
    expect(queryByText(/Offline\. Turn Online on/)).not.toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === "get_song_context")).toBe(false);
  });

  it("keeps cached context visible without an offline notice after switching offline (#2552)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_song_context") {
        return {
          artist_begin_date: "2001-12-18",
          critiquebrainz_rating: null,
          critiquebrainz_review_links: [],
        };
      }
      return null;
    });

    playerStore.currentSong = mockSong;
    const { findByText, queryByText } = render(RightPanel);

    expect(await findByText("Artist information")).toBeInTheDocument();

    prefs.onlineEnabled = false;
    flushSync();

    expect(await findByText("Artist information")).toBeInTheDocument();
    expect(queryByText(/Offline\. Turn Online on/)).not.toBeInTheDocument();
  });

  it("describes a selected song instead of the playing one, without the live pipeline (info sidebar context)", () => {
    playerStore.currentSong = mockSong;
    inspectorStore.setSelection("album-view", { ...mockSong, id: 7, genre: "Jazz" });
    const { getByText, queryByText, queryByRole } = render(RightPanel);

    expect(getByText("Selected song")).toBeInTheDocument();
    expect(queryByText("Jazz")).not.toBeInTheDocument();
    expect(queryByRole("heading", { name: "Now playing" })).not.toBeInTheDocument();
    expect(queryByText("Processing")).not.toBeInTheDocument();
  });

  it("shows context for a selected song even when nothing is playing", () => {
    inspectorStore.setSelection("album-view", mockSong);
    const { getByText, queryByText } = render(RightPanel);

    expect(getByText("Selected song")).toBeInTheDocument();
    expect(queryByText(/nothing playing/i)).not.toBeInTheDocument();
  });

  it("offers a way back to Now Playing while describing something else, and takes it", async () => {
    playerStore.currentSong = mockSong;
    inspectorStore.setSelection("album-view", { ...mockSong, id: 7 });
    const { getByRole, queryByRole } = render(RightPanel);

    await fireEvent.click(getByRole("button", { name: "Now playing" }));

    expect(getByRole("heading", { name: "Now playing" })).toBeInTheDocument();
    expect(queryByRole("button", { name: "Now playing" })).not.toBeInTheDocument();
    expect(queryByRole("heading", { name: "Selected song" })).not.toBeInTheDocument();
  });

  it("offers no way back when the panel already shows Now Playing, or nothing is playing", () => {
    playerStore.currentSong = mockSong;
    const playing = render(RightPanel);
    expect(playing.queryByRole("button", { name: "Now playing" })).not.toBeInTheDocument();
    playing.unmount();

    playerStore.currentSong = undefined;
    inspectorStore.setSelection("album-view", mockSong);
    const idle = render(RightPanel);
    expect(idle.queryByRole("button", { name: "Now playing" })).not.toBeInTheDocument();
  });

  it("shows actionable empty state with Edit tags, Help link, and Get Picard when Picard is not installed", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_song_context") return null;
      return null;
    });

    picardStore.path = null;
    playerStore.currentSong = mockSong;
    const { findByText, findByRole } = render(RightPanel);

    expect(await findByText("No details for this song yet")).toBeInTheDocument();
    expect(
      await findByText(
        "Luminous shows what is saved in the song's tags. Fill them in and they appear here.",
      ),
    ).toBeInTheDocument();

    const editTagsBtn = await findByRole("button", { name: "Edit tags" });
    expect(editTagsBtn).toBeInTheDocument();

    const getPicardBtn = await findByRole("button", { name: "Get MusicBrainz Picard" });
    expect(getPicardBtn).toBeInTheDocument();
    await fireEvent.click(getPicardBtn);
    expect(openExternalUrlMock).toHaveBeenCalledWith("https://picard.musicbrainz.org");

    const helpBtn = await findByRole("button", { name: "Learn how to get metadata & bios" });
    // The link is part of the description, not a line of its own under the buttons.
    expect(helpBtn.closest("p")).toHaveTextContent("Fill them in and they appear here.");
    await fireEvent.click(helpBtn);
    expect(openExternalUrlMock).toHaveBeenCalledWith(
      "https://esoltys.dev/luminous/guide/en/#metadata-enrichment",
    );
  });

  it("shows Open folder in Picard button in empty state when Picard is available and song is local", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_song_context") return null;
      return null;
    });

    picardStore.path = "/usr/bin/picard";
    playerStore.currentSong = mockSong;
    const openInPicardSpy = vi.spyOn(picardUtils, "openInPicard").mockResolvedValue();

    const { findByRole, findByText } = render(RightPanel);

    const picardBtn = await findByRole("button", { name: "Open folder in Picard" });
    expect(picardBtn).toBeInTheDocument();

    expect(await findByText("/music")).toBeInTheDocument();

    await fireEvent.click(picardBtn);
    expect(openInPicardSpy).toHaveBeenCalledWith([mockSong.id]);
  });

  it("opens TagEditor when clicking Edit tags in empty state", async () => {
    tagEditorStore.close();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_song_context") return null;
      return null;
    });

    playerStore.currentSong = mockSong;
    const { findByRole } = render(RightPanel);

    const editTagsBtn = await findByRole("button", { name: "Edit tags" });
    await fireEvent.click(editTagsBtn);

    expect(tagEditorStore.isOpen).toBe(true);
    expect(tagEditorStore.target).toEqual({ kind: "song", songId: mockSong.id });
    tagEditorStore.close();
  });

  it("resets scroll position to top when the inspected subject changes", async () => {
    playerStore.currentSong = mockSong;
    const { container } = render(RightPanel);
    const scrollEl = container.querySelector(".overflow-y-auto") as HTMLDivElement;
    expect(scrollEl).not.toBeNull();

    // Simulate user having scrolled down
    scrollEl.scrollTop = 300;
    expect(scrollEl.scrollTop).toBe(300);

    // Switch subject to another song
    playerStore.currentSong = { ...mockSong, id: 99, title: "New Track" };
    flushSync();

    expect(scrollEl.scrollTop).toBe(0);
  });

  it("uses MBID-aware empty-state copy when a song has an MBID but no context sections (#2509)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_song_context") return null;
      return null;
    });

    playerStore.currentSong = {
      ...mockSong,
      musicbrainz_track_id: "5b11f4ce-a62d-471e-81fc-a69a8278c7da",
    };

    const { findByText, queryByText } = render(RightPanel);
    expect(await findByText("No details for this song yet")).toBeInTheDocument();
    expect(
      await findByText("No artist bio, facts, or links were found for this song yet."),
    ).toBeInTheDocument();
    expect(
      queryByText(
        "Luminous shows what is saved in the song's tags. Fill them in and they appear here.",
      ),
    ).not.toBeInTheDocument();
  });
});
