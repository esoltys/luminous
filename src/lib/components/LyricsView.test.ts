import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, waitFor, fireEvent } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import LyricsView from "./LyricsView.svelte";
import { playerStore } from "../stores/player.svelte";
import { prefs } from "../stores/prefs.svelte";
import { i18n } from "../stores/i18n.svelte";
import type { Song } from "../types";

const SYNCED_LYRICS = [
  "[00:24.09] I hate living by the hospital",
  "[01:00.43] Baby, it's Halloween",
  "[01:08.72] And we can be anything",
  "[02:41.37] Baby, it's Halloween",
  "[02:49.13] There's a last time for everything",
].join("\n");

let getLyricsResult: string | { text: string; source: string } = SYNCED_LYRICS;
let getOffsetResult: number = 0;

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => {
    if (cmd === "get_lyrics") return Promise.resolve(getLyricsResult);
    if (cmd === "get_lyrics_offset") return Promise.resolve(getOffsetResult);
    return Promise.resolve(null);
  }),
}));

const mockSong: Song = {
  id: 12856,
  source: "local_file",
  filetype: "MP3",
  path: "/music/halloween.mp3",
  title: "Halloween",
  artist: "Phoebe Bridgers",
  album: "Punisher",
  album_artist: "Phoebe Bridgers",
  genre: "Indie",
  compilation: false,
  length_nanosec: 271_308_000_000,
  beginning_nanosec: 0,
  end_nanosec: 271_308_000_000,
  rating: -1,
  playcount: 0,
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

describe("LyricsView.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    getLyricsResult = SYNCED_LYRICS;
    playerStore.currentSong = undefined;
    playerStore.positionNanosec = 0;
    // jsdom has no element scrolling; stub both so tests can assert which
    // behavior ("auto" vs "smooth") LyricsView requested, and that it never
    // reaches for scrollIntoView, which would also scroll the app shell (#2600).
    if (!Element.prototype.scrollTo) {
      Element.prototype.scrollTo = () => {};
    }
    if (!Element.prototype.scrollIntoView) {
      Element.prototype.scrollIntoView = () => {};
    }
    vi.spyOn(Element.prototype, "scrollTo").mockImplementation(() => {});
    vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {});
  });

  it("shows the not-playing state when no song is loaded", () => {
    const { getAllByText } = render(LyricsView);
    // Rendered in both the header (song title slot) and the empty-state body.
    expect(getAllByText("Nothing playing").length).toBeGreaterThan(0);
  });

  it.each([
    ['{"code":"lyricsUnreachable"}', "Couldn't search for lyrics", "Check your connection"],
    ['{"code":"lyricsNotFound"}', "No lyrics available", "No lyrics found"],
    ["database is locked", "Couldn't search for lyrics", "Show details"],
  ])("tells a failed search from an empty one: %s", async (error, heading, hint) => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(invoke).mockImplementationOnce(() => Promise.reject(error));
    playerStore.currentSong = { ...mockSong };

    const { findByText, container } = render(LyricsView);

    await findByText(new RegExp(heading));
    expect(container).toHaveTextContent(hint);
  });

  it("highlights the lyric line matching the current playback position, not an earlier line with identical text", async () => {
    playerStore.currentSong = mockSong;
    // 2:43 — between the second "Baby, it's Halloween" (2:41.37) and the
    // following line (2:49.13); the first occurrence of that same text sits
    // at 1:00.43 and must NOT be the one marked active.
    playerStore.positionNanosec = 163_000_000_000;

    const { getAllByText } = render(LyricsView);

    await waitFor(() => {
      const matches = getAllByText("Baby, it's Halloween");
      expect(matches).toHaveLength(2);
    });

    const matches = getAllByText("Baby, it's Halloween");
    // Each line is a <p> holding the seek button; the <p> carries the highlight classes.
    expect(matches[0].closest("p")!.className).not.toContain("scale-105");
    expect(matches[1].closest("p")!.className).toContain("scale-105");
  });

  it("jumps to the active line instantly on first render instead of animating (avoids losing the race with scroll-position restore)", async () => {
    playerStore.currentSong = mockSong;
    playerStore.positionNanosec = 163_000_000_000;

    render(LyricsView);

    await waitFor(() => {
      expect(Element.prototype.scrollTo).toHaveBeenCalled();
    });
    const firstCall = (Element.prototype.scrollTo as ReturnType<typeof vi.fn>).mock.calls[0];
    expect(firstCall[0]).toMatchObject({ behavior: "auto" });
    expect(Element.prototype.scrollIntoView).not.toHaveBeenCalled();
  });

  it("falls back to plain text when lyrics aren't in synced LRC format", async () => {
    getLyricsResult = "Just some plain, unsynced lyrics.";
    playerStore.currentSong = mockSong;

    const { getByText } = render(LyricsView);

    await waitFor(() => {
      expect(getByText("Just some plain, unsynced lyrics.")).toBeInTheDocument();
    });
    expect(getByText("Synced lyrics not available. Showing plain text.")).toBeInTheDocument();
  });

  it("renders only a single unmark instrumental button in the header when an instrumental track is active", async () => {
    playerStore.currentSong = {
      ...mockSong,
      is_instrumental: true,
    };

    const { getAllByText, getByText } = render(LyricsView);

    expect(getByText("Instrumental song")).toBeInTheDocument();
    expect(
      getByText("This song is marked as instrumental. Online lyrics search is bypassed."),
    ).toBeInTheDocument();

    const buttons = getAllByText("Unmark instrumental");
    expect(buttons).toHaveLength(1);

    await fireEvent.click(buttons[0]);
    expect(invoke).toHaveBeenCalledWith("set_instrumental", {
      songId: mockSong.id,
      isInstrumental: false,
    });
  });

  it("renders dir='auto' on synced and plain lyric elements for RTL support", async () => {
    playerStore.currentSong = mockSong;
    const { container } = render(LyricsView);

    await waitFor(() => {
      const lineEls = container.querySelectorAll("p[data-index]");
      expect(lineEls.length).toBeGreaterThan(0);
      expect(lineEls[0].getAttribute("dir")).toBe("auto");
    });
  });

  it("highlights words individually when Enhanced LRC word tags are present", async () => {
    getLyricsResult = "[00:10.00]<00:10.00>First <00:10.50>Second <00:11.00>Third";
    playerStore.currentSong = mockSong;
    // Position at 10.7s: First and Second are sung, Third is future
    playerStore.positionNanosec = 10_700_000_000;

    const { getByText } = render(LyricsView);

    await waitFor(() => {
      expect(getByText("First")).toBeInTheDocument();
      expect(getByText("Second")).toBeInTheDocument();
      expect(getByText("Third")).toBeInTheDocument();
    });

    const firstWord = getByText("First");
    const secondWord = getByText("Second");
    const thirdWord = getByText("Third");

    expect(firstWord.className).toContain("opacity-100");
    expect(secondWord.className).toContain("opacity-100");
    expect(thirdWord.className).toContain("opacity-40");
  });

  it("renders offset nudge buttons and calls set_lyrics_offset when clicked", async () => {
    getOffsetResult = 0;
    playerStore.currentSong = mockSong;
    const { getByRole } = render(LyricsView);

    await waitFor(() => {
      expect(getByRole("button", { name: "Show lyrics 0.5 s earlier" })).toBeInTheDocument();
      expect(getByRole("button", { name: "Show lyrics 0.5 s later" })).toBeInTheDocument();
      expect(document.getElementById("lyrics-offset-value")).toHaveTextContent("0.0s");
    });

    await fireEvent.click(getByRole("button", { name: "Show lyrics 0.5 s earlier" }));

    expect(invoke).toHaveBeenCalledWith("set_lyrics_offset", {
      songId: mockSong.id,
      offsetMs: 500,
    });

    await waitFor(() => {
      expect(document.getElementById("lyrics-offset-value")).toHaveTextContent("+0.5s");
    });
  });

  it("formats the offset controls for the French locale", async () => {
    await i18n.setLocale("fr-CA");
    try {
      getOffsetResult = 1500;
      playerStore.currentSong = mockSong;
      const { getByRole } = render(LyricsView);

      await waitFor(() => {
        expect(document.getElementById("lyrics-offset-value")).toHaveTextContent("+1,5 s");
      });
      expect(
        getByRole("button", { name: "Afficher les paroles 0,5 s plus tôt" }),
      ).toHaveTextContent("+0,5 s");
      expect(
        getByRole("button", { name: "Afficher les paroles 0,5 s plus tard" }),
      ).toHaveTextContent(/^[-−]0,5 s$/);
    } finally {
      i18n.currentLocale = "en-CA";
      getOffsetResult = 0;
    }
  });

  it("drops a previous song's offset that resolves after the song changed", async () => {
    let resolveOldOffset!: (ms: number) => void;
    vi.mocked(invoke).mockImplementation(((cmd: string, args?: { songId?: number }) => {
      if (cmd === "get_lyrics") return Promise.resolve(getLyricsResult);
      if (cmd === "get_lyrics_offset") {
        if (args?.songId === mockSong.id) {
          return new Promise<number>((resolve) => (resolveOldOffset = resolve));
        }
        return Promise.resolve(0);
      }
      return Promise.resolve(null);
    }) as typeof invoke);

    playerStore.currentSong = mockSong;
    const { getByText, queryByText } = render(LyricsView);
    await waitFor(() => expect(resolveOldOffset).toBeDefined());

    playerStore.currentSong = { ...mockSong, id: mockSong.id + 1 };
    await waitFor(() => expect(getByText("0.0s")).toBeInTheDocument());

    resolveOldOffset(1500);
    await Promise.resolve();
    await waitFor(() => expect(queryByText("+1.5s")).not.toBeInTheDocument());
    expect(getByText("0.0s")).toBeInTheDocument();
  });

  it("renders the lyrics source badge with provider label and accessible HelpTip", async () => {
    getLyricsResult = { text: SYNCED_LYRICS, source: "lrclib" };
    playerStore.currentSong = mockSong;

    const { getByTestId } = render(LyricsView);

    await waitFor(() => {
      const badge = getByTestId("lyrics-source-badge");
      expect(badge).toBeInTheDocument();
      expect(badge).toHaveTextContent("LRCLIB");
    });
  });

  it("updates lyrics source badge to Manual after saving manual edits", async () => {
    getLyricsResult = { text: SYNCED_LYRICS, source: "sidecar" };
    playerStore.currentSong = mockSong;

    const { getByTestId, getByText } = render(LyricsView);

    await waitFor(() => {
      expect(getByTestId("lyrics-source-badge")).toHaveTextContent("Sidecar");
    });

    // Enter edit mode
    await fireEvent.click(getByText("Edit"));

    // Save edited lyrics
    await fireEvent.click(getByText("Save"));

    await waitFor(() => {
      expect(getByTestId("lyrics-source-badge")).toHaveTextContent("Manual");
    });
  });

  it("renders Reject Online Lyrics button for online lyrics and invokes reject_song_lyrics", async () => {
    getLyricsResult = { text: SYNCED_LYRICS, source: "lrclib" };
    playerStore.currentSong = mockSong;
    prefs.onlineEnabled = true;

    const { getByText, queryByText } = render(LyricsView);

    await waitFor(() => {
      expect(getByText("Reject online lyrics")).toBeInTheDocument();
    });

    await fireEvent.click(getByText("Reject online lyrics"));

    expect(invoke).toHaveBeenCalledWith("reject_song_lyrics", { songId: mockSong.id });
  });

  it("opens the lyrics share card on the line being sung (#2590)", async () => {
    playerStore.currentSong = mockSong;
    // 2:43, inside the second "Baby, it's Halloween" (index 3 of the five lines).
    playerStore.positionNanosec = 163_000_000_000;

    const { getByRole, findByRole } = render(LyricsView);
    await fireEvent.click(await findByRole("button", { name: "Share card…" }));

    const picker = await findByRole("list", { name: "Lyrics to share" });
    const pressed = [...picker.querySelectorAll('button[aria-pressed="true"]')].map((b) =>
      b.textContent?.trim(),
    );
    // Two lines by default, starting on the sung line.
    expect(pressed).toEqual(["Baby, it's Halloween", "There's a last time for everything"]);
    expect(picker.querySelector('[data-line="3"]')).toHaveAttribute("aria-pressed", "true");

    // Shift-click upwards stretches the excerpt back to that line.
    await fireEvent.click(getByRole("button", { name: "Baby, it's Halloween", pressed: false }), {
      shiftKey: true,
    });
    const range = [...picker.querySelectorAll('button[aria-pressed="true"]')].map((b) =>
      b.getAttribute("data-line"),
    );
    expect(range).toEqual(["1", "2", "3"]);
  });

  it("offers no share button for an instrumental track", () => {
    playerStore.currentSong = { ...mockSong, is_instrumental: true };
    const { queryByRole } = render(LyricsView);
    expect(queryByRole("button", { name: "Share card…" })).toBeNull();
  });

  it("lights an active break's three dots in order across the break and keeps the placeholder accessible name", async () => {
    getLyricsResult = [
      "[00:10.00]<00:10.00>Singing <00:11.00>stops<00:12.00>",
      "[00:24.00]<00:24.00>Singing <00:25.00>resumes",
    ].join("\n");
    playerStore.currentSong = mockSong;
    // Break runs from 12s to 24s (12s total: 0-4s -> 1 dot, 4-8s -> 2 dots, 8-12s -> 3 dots).
    playerStore.positionNanosec = 13_000_000_000;

    const { getByRole } = render(LyricsView);

    const breakBtn = await waitFor(() => getByRole("button", { name: "•••" }));
    const litAtStart = () =>
      [...breakBtn.querySelectorAll("[data-break-dot]")].map((d) => d.getAttribute("data-lit"));
    expect(litAtStart()).toEqual(["true", "false", "false"]);
    for (const dot of breakBtn.querySelectorAll("[data-break-dot]")) {
      expect(dot).toHaveClass("break-dot", "motion-reduce:transition-none");
    }

    playerStore.positionNanosec = 17_000_000_000;
    await waitFor(() => {
      expect(litAtStart()).toEqual(["true", "true", "false"]);
    });

    playerStore.positionNanosec = 21_000_000_000;
    await waitFor(() => {
      expect(litAtStart()).toEqual(["true", "true", "true"]);
    });
  });
});
