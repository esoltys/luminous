import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import CoverArt from "./CoverArt.svelte";
import { prefs } from "../stores/prefs.svelte";
import { collectionStore } from "../stores/collection.svelte";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onResized: vi.fn().mockResolvedValue(() => {}),
    onMoved: vi.fn().mockResolvedValue(() => {}),
  }),
}));

describe("CoverArt.svelte - fanart.tv cover fallback (#1277)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    prefs.onlineEnabled = true;
  });

  it("shows the fanart.tv cover once the iTunes lookup misses", async () => {
    let coverLookups = 0;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_cover_art_uri") {
        // First lookup: nothing yet. After iTunes misses, the backend
        // resolves the song's fanart.tv cover as its fallback.
        return coverLookups++ === 0 ? null : "luminous-art://abc_fanart_cover.jpg";
      }
      return null;
    });

    const { container } = render(CoverArt, { props: { songId: 7 } });

    await vi.waitFor(() => {
      expect(container.querySelector("img")?.getAttribute("src")).toContain("abc_fanart_cover.jpg");
    });
    expect(invoke).toHaveBeenCalledWith("fetch_remote_cover", { songId: 7 });
  });

  it("shows the placeholder when neither iTunes nor fanart.tv has a cover", async () => {
    vi.mocked(invoke).mockResolvedValue(null);

    const { container } = render(CoverArt, { props: { songId: 7 } });

    await vi.waitFor(() => {
      expect(vi.mocked(invoke).mock.calls.filter(([c]) => c === "get_cover_art_uri")).toHaveLength(
        2,
      );
    });
    expect(container.querySelector("img")).toBeNull();
  });

  it("never asks the backend to fetch a remote cover while Offline (#1398)", async () => {
    prefs.onlineEnabled = false;
    vi.mocked(invoke).mockResolvedValue(null);

    render(CoverArt, { props: { songId: 7 } });

    await vi.waitFor(() => {
      expect(vi.mocked(invoke).mock.calls.some(([c]) => c === "get_cover_art_uri")).toBe(true);
    });
    expect(vi.mocked(invoke).mock.calls.some(([c]) => c === "fetch_remote_cover")).toBe(false);
  });

  it("shows the placeholder without asking the backend for a song no longer in the library (#1870)", () => {
    vi.mocked(invoke).mockResolvedValue(null);

    const { container } = render(CoverArt, { props: { songId: 0 } });

    expect(container.querySelector("img")).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });
});

describe("CoverArt.svelte - rescanned covers reload (#1755)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.coverArtVersion = 0;
  });

  it("changes the image URL when the cover-art version is bumped", async () => {
    const { container } = render(CoverArt, { props: { songId: 7, artAutomatic: "album-1.jpg" } });
    const src = () => container.querySelector("img")?.getAttribute("src");
    await vi.waitFor(() => expect(src()).toContain("album-1.jpg"));
    const before = src();

    collectionStore.coverArtVersion = 1;

    await vi.waitFor(() => expect(src()).not.toBe(before));
    expect(src()).toMatch(/[?&]v=1$/);
  });
});

describe("CoverArt.svelte - remote cover propagation (#1823)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    prefs.onlineEnabled = true;
    collectionStore.songs = [
      {
        id: 50,
        source: "web_dav",
        filetype: "FLAC",
        title: "Track 1",
        artist: "Remote Artist",
        album: "Remote Album",
        art_embedded: false,
        art_automatic: undefined,
        art_manual: undefined,
        art_unset: false,
        compilation: false,
        beginning_nanosec: 0,
        end_nanosec: 0,
        rating: 0,
        playcount: 0,
        skipcount: 0,
        unavailable: false,
        loved: 0,
        is_instrumental: false,
        not_included: false,
        isLive: false,

        bpm_detected: false,

        key_detected: false,
      },
      {
        id: 51,
        source: "web_dav",
        filetype: "FLAC",
        title: "Track 2",
        artist: "Remote Artist",
        album: "Remote Album",
        art_embedded: false,
        art_automatic: undefined,
        art_manual: undefined,
        art_unset: false,
        compilation: false,
        beginning_nanosec: 0,
        end_nanosec: 0,
        rating: 0,
        playcount: 0,
        skipcount: 0,
        unavailable: false,
        loved: 0,
        is_instrumental: false,
        not_included: false,
        isLive: false,

        bpm_detected: false,

        key_detected: false,
      },
    ];
    collectionStore.albums = [
      {
        album: "Remote Album",
        artist: "Remote Artist",
        year: 2024,
        track_count: 2,
        disc_count: 1,
        art_embedded: false,
        art_automatic: null,
        art_manual: null,
        rating: -1,
        total_duration_nanosec: 0,
        sample_song_id: 50,
      },
    ];
  });

  it("propagates fetched remote cover filename to collectionStore songs and albums", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_cover_art_uri") return null;
      if (cmd === "fetch_remote_cover") return "album-remote-123.jpg";
      return null;
    });

    const { container } = render(CoverArt, { props: { songId: 50 } });

    await vi.waitFor(() => {
      expect(container.querySelector("img")?.getAttribute("src")).toContain("album-remote-123.jpg");
    });

    expect(collectionStore.songs[0].art_automatic).toBe("album-remote-123.jpg");
    expect(collectionStore.songs[1].art_automatic).toBe("album-remote-123.jpg");
    expect(collectionStore.albums[0].art_automatic).toBe("album-remote-123.jpg");
  });
});

describe("CoverArt.svelte - image fit", () => {
  it("uses object-cover by default and object-contain when contain is true", async () => {
    const defaultRender = render(CoverArt, {
      props: { songId: 7, artAutomatic: "https://example.com/cover.png" },
    });
    await vi.waitFor(() => {
      const img = defaultRender.container.querySelector("img");
      expect(img).toHaveClass("object-cover");
      expect(img).not.toHaveClass("object-contain");
    });

    const containRender = render(CoverArt, {
      props: { songId: 7, artAutomatic: "https://example.com/logo.png", contain: true },
    });
    await vi.waitFor(() => {
      const img = containRender.container.querySelector("img");
      expect(img).toHaveClass("object-contain");
      expect(img).not.toHaveClass("object-cover");
    });
  });
});

describe("CoverArt.svelte - manual cover size (#2372)", () => {
  it("loads a manual cover file itself, not its thumbnail, at full resolution", () => {
    for (const [fullResolution, form] of [
      [false, "thumb"],
      [true, "local"],
    ] as const) {
      const { container, unmount } = render(CoverArt, {
        props: { songId: 7, artManual: "/music/folder.jpg", fullResolution },
      });
      expect(container.querySelector("img")?.getAttribute("src")).toContain(`/${form}/`);
      unmount();
    }
  });
});

describe("CoverArt.svelte - low-resolution rejection (#2713)", () => {
  it("rejects an image that is too low resolution for its rendered box and calls onError", async () => {
    vi.mocked(invoke).mockResolvedValue(null);
    const onError = vi.fn();
    const { container } = render(CoverArt, {
      props: {
        songId: 7,
        artManual: "https://example.com/favicon.ico",
        onError,
      },
    });

    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });

    Object.defineProperties(img, {
      naturalWidth: { value: 32, configurable: true },
      naturalHeight: { value: 32, configurable: true },
      clientWidth: { value: 180, configurable: true },
      clientHeight: { value: 180, configurable: true },
    });

    await fireEvent.load(img);

    await vi.waitFor(() => {
      expect(container.querySelector("img")).toBeNull();
      expect(onError).toHaveBeenCalledTimes(1);
    });
  });

  it("keeps a rejected image rejected when the same art is loaded again (#2975)", async () => {
    const props = { songId: undefined, artAutomatic: "https://example.com/favicon.ico" };
    const { container, rerender } = render(CoverArt, { props: { ...props, contain: true } });

    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });
    Object.defineProperties(img, {
      naturalWidth: { value: 32, configurable: true },
      naturalHeight: { value: 32, configurable: true },
      clientWidth: { value: 160, configurable: true },
      clientHeight: { value: 160, configurable: true },
    });
    await fireEvent.load(img);
    await vi.waitFor(() => expect(container.querySelector("img")).toBeNull());

    // Any dependency of the loading effect re-runs it with the same art.
    collectionStore.coverArtVersion++;
    await tick();
    expect(container.querySelector("img")).toBeNull();

    // A different source gets its own chance.
    await rerender({ artAutomatic: "https://example.com/logo.png" });
    await vi.waitFor(() =>
      expect(container.querySelector("img")?.getAttribute("src")).toContain("logo.png"),
    );
  });

  it("calls onError when the lookup after a rejection returns the same image (#2975)", async () => {
    prefs.onlineEnabled = true;
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_cover_art_uri" ? "luminous-art://abc_cover.jpg" : null,
    );
    const onError = vi.fn();
    const { container } = render(CoverArt, { props: { songId: 7, onError } });

    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });
    await fireEvent.error(img);

    await vi.waitFor(() => expect(onError).toHaveBeenCalledTimes(1));
    expect(container.querySelector("img")).toBeNull();
  });

  it("keeps valid radio station logos (`contain`) in large frames without calling fetch_remote_cover", async () => {
    vi.mocked(invoke).mockClear();
    const onError = vi.fn();
    const { container } = render(CoverArt, {
      props: {
        songId: 7,
        artAutomatic: "https://example.com/station-logo.png",
        fullResolution: true,
        contain: true,
        onError,
      },
    });

    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });

    Object.defineProperties(img, {
      naturalWidth: { value: 64, configurable: true },
      naturalHeight: { value: 64, configurable: true },
      clientWidth: { value: 380, configurable: true },
      clientHeight: { value: 380, configurable: true },
    });

    await fireEvent.load(img);

    expect(container.querySelector("img")).not.toBeNull();
    expect(onError).not.toHaveBeenCalled();
    expect(vi.mocked(invoke).mock.calls.some(([c]) => c === "fetch_remote_cover")).toBe(false);
  });

  it("still rejects degenerate images (< 16px) for `contain` without calling fetch_remote_cover", async () => {
    vi.mocked(invoke).mockClear();
    const onError = vi.fn();
    const { container } = render(CoverArt, {
      props: {
        songId: 7,
        artAutomatic: "https://example.com/pixel.png",
        fullResolution: true,
        contain: true,
        onError,
      },
    });

    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });

    Object.defineProperties(img, {
      naturalWidth: { value: 1, configurable: true },
      naturalHeight: { value: 1, configurable: true },
      clientWidth: { value: 380, configurable: true },
      clientHeight: { value: 380, configurable: true },
    });

    await fireEvent.load(img);

    await vi.waitFor(() => {
      expect(container.querySelector("img")).toBeNull();
      expect(onError).toHaveBeenCalledTimes(1);
    });
    expect(vi.mocked(invoke).mock.calls.some(([c]) => c === "fetch_remote_cover")).toBe(false);
    expect(container.querySelector('[data-testid="cover-broadcast-fallback"]')).toBeInTheDocument();
  });

  it("renders the broadcast fallback icon instead of music note when `contain` has no art", () => {
    const { container } = render(CoverArt, {
      props: {
        songId: undefined,
        contain: true,
      },
    });
    expect(container.querySelector('[data-testid="cover-broadcast-fallback"]')).toBeInTheDocument();
    expect(container.querySelector('[data-testid="cover-generated-fallback"]')).toBeNull();
  });

  it("draws the same generated art for the same seed and different art for another (#3239)", () => {
    const art = (seed: string) => {
      const { container, unmount } = render(CoverArt, { props: { songId: undefined, seed } });
      const el = container.querySelector<HTMLElement>('[data-testid="cover-generated-fallback"]');
      const bg = el?.style.backgroundImage;
      unmount();
      return bg;
    };
    expect(art("album-a")).toBeTruthy();
    expect(art("album-a")).toBe(art("album-a"));
    expect(art("album-a")).not.toBe(art("album-b"));
  });
});

describe("CoverArt.svelte - radio logo in the immersive frame (#3241)", () => {
  async function loadLogo(natural: number, frame = 380) {
    vi.mocked(invoke).mockResolvedValue(null);
    const result = render(CoverArt, {
      props: {
        songId: 7,
        artAutomatic: "https://example.com/logo.png",
        fullResolution: true,
        contain: true,
      },
    });
    const img = await vi.waitFor(() => {
      const el = result.container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });
    Object.defineProperties(img, {
      naturalWidth: { value: natural, configurable: true },
      naturalHeight: { value: natural, configurable: true },
      clientWidth: { value: frame, configurable: true },
      clientHeight: { value: frame, configurable: true },
    });
    await fireEvent.load(img);
    await tick();
    return result.container;
  }

  it("fills the frame with a logo that needs no more than a 2x stretch", async () => {
    const container = await loadLogo(256);
    expect(container.querySelector("img")?.className).toContain("w-full");
    expect(container.querySelector('[data-testid="cover-broadcast-fallback"]')).toBeNull();
  });

  it("shows a smaller logo in the bottom left corner over the generated art", async () => {
    const container = await loadLogo(96);
    const img = container.querySelector("img")!;
    expect(img.className).toContain("bottom-3");
    expect(img.className).toContain("left-3");
    expect(img.getAttribute("style")).toContain("width: 96px");
    expect(container.querySelector('[data-testid="cover-broadcast-fallback"]')).toBeInTheDocument();
  });

  it("leaves the generated art alone when the logo is too small to show", async () => {
    const container = await loadLogo(24);
    await vi.waitFor(() => expect(container.querySelector("img")).toBeNull());
    expect(container.querySelector('[data-testid="cover-broadcast-fallback"]')).toBeInTheDocument();
  });
});

describe("CoverArt.svelte - format on generated covers (#3298)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(invoke).mockResolvedValue(null);
  });

  it("names the song's format when there is no cover", () => {
    const { getByText } = render(CoverArt, { props: { songId: undefined, format: "WAV" } });
    expect(getByText("WAV")).toHaveTextContent("Format: WAV");
  });

  it("shows no format over real cover art", async () => {
    const { container, queryByText } = render(CoverArt, {
      props: { songId: 7, artManual: "https://example.com/c.jpg", format: "WAV" },
    });
    await tick();
    expect(container.querySelector("img")).not.toBeNull();
    expect(queryByText("WAV")).toBeNull();
  });

  it.each(["UNKNOWN", "STREAM"] as const)("shows nothing for %s", (format) => {
    const { queryByText } = render(CoverArt, { props: { songId: undefined, format } });
    expect(queryByText(/Format/)).toBeNull();
  });
});

describe("CoverArt.svelte - full-resolution retry on low-res load (#3450)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    prefs.onlineEnabled = false;
  });

  it("retries once with fullResolution: true before giving up on a low-resolution image", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args: unknown) => {
      if (cmd === "get_cover_art_uri" && (args as { fullResolution?: boolean }).fullResolution) {
        return "luminous-art://embedded/album-1.jpg?p=%2Fmusic%2Fsong.flac";
      }
      return null;
    });

    const { container } = render(CoverArt, {
      props: { songId: 7, artEmbedded: true, artAutomatic: "album-1.jpg" },
    });
    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });
    Object.defineProperties(img, {
      naturalWidth: { value: 32, configurable: true },
      naturalHeight: { value: 32, configurable: true },
      clientWidth: { value: 180, configurable: true },
      clientHeight: { value: 180, configurable: true },
    });

    await fireEvent.load(img);

    await vi.waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_cover_art_uri", {
        songId: 7,
        fullResolution: true,
      });
      expect(container.querySelector("img")?.getAttribute("src")).toContain("embedded/album-1.jpg");
    });
  });

  it("falls back to generated cover when the full-resolution retry returns no new URI", async () => {
    vi.mocked(invoke).mockResolvedValue(null);

    const { container } = render(CoverArt, {
      props: { songId: 7, artEmbedded: true, artAutomatic: "album-1.jpg" },
    });
    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });
    Object.defineProperties(img, {
      naturalWidth: { value: 32, configurable: true },
      naturalHeight: { value: 32, configurable: true },
      clientWidth: { value: 180, configurable: true },
      clientHeight: { value: 180, configurable: true },
    });

    await fireEvent.load(img);

    await vi.waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_cover_art_uri", {
        songId: 7,
        fullResolution: true,
      });
      expect(container.querySelector("img")).toBeNull();
    });
  });

  it("also retries with fullResolution: true when the caller passed only songId", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args: unknown) => {
      if (cmd === "get_cover_art_uri") {
        return (args as { fullResolution?: boolean }).fullResolution
          ? "luminous-art://embedded/album-7.jpg?p=%2Fmusic%2Fsong.flac"
          : "luminous-art://album-7.jpg";
      }
      return null;
    });

    const { container } = render(CoverArt, { props: { songId: 7 } });
    const img = await vi.waitFor(() => {
      const el = container.querySelector("img");
      expect(el).not.toBeNull();
      return el!;
    });
    Object.defineProperties(img, {
      naturalWidth: { value: 32, configurable: true },
      naturalHeight: { value: 32, configurable: true },
      clientWidth: { value: 180, configurable: true },
      clientHeight: { value: 180, configurable: true },
    });

    await fireEvent.load(img);

    await vi.waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_cover_art_uri", {
        songId: 7,
        fullResolution: true,
      });
      expect(container.querySelector("img")?.getAttribute("src")).toContain("embedded/album-7.jpg");
    });
  });
});
