import { describe, it, expect, beforeEach, vi } from "vitest";
import { render } from "@testing-library/svelte";
import { tick } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
  })),
}));

import ImmersiveCover from "./ImmersiveCover.svelte";
import { playerStore } from "../stores/player.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import type { Song } from "../types";

describe("ImmersiveCover.svelte (#2372)", () => {
  const song = {
    id: 42,
    source: "local_file",
    title: "Neon Horizon",
    artist: "Synthwave Collective",
    album: "Midnight Grid",
    art_embedded: false,
  } as Song;

  beforeEach(() => {
    vi.mocked(listen).mockImplementation(async () => () => {});
    vi.mocked(invoke).mockImplementation(async () => null);
    playerStore.currentSong = song;
    windowLayoutStore.isFullscreen = false;
  });

  it("keeps the fixed cover in a window and scales it with the screen in fullscreen", async () => {
    const { getByTestId } = render(ImmersiveCover);
    const frame = getByTestId("immersive-cover-frame");
    expect(frame.className).toContain("md:w-[380px]");
    expect(frame.className).not.toContain("vh");

    windowLayoutStore.isFullscreen = true;
    await tick();
    expect(frame.className).toContain("w-[min(65vh,45vw)]");
    expect(frame.className).not.toContain("380px");
    expect(getByTestId("immersive-cover-details").className).toContain("max-w-[40vw]");
  });

  it("shows originalyear after the album name when both years are present", () => {
    playerStore.currentSong = { ...song, originalyear: 2015, year: 2024 };
    const { getByText } = render(ImmersiveCover);
    expect(getByText("Midnight Grid (2015)")).toBeTruthy();
  });

  it("falls back to year when originalyear is missing or zero", () => {
    playerStore.currentSong = { ...song, originalyear: 0, year: 2021 };
    const { getByText } = render(ImmersiveCover);
    expect(getByText("Midnight Grid (2021)")).toBeTruthy();
  });

  it("omits parentheses when both originalyear and year are missing or zero", () => {
    playerStore.currentSong = { ...song, originalyear: 0, year: null };
    const { getByText } = render(ImmersiveCover);
    expect(getByText("Midnight Grid")).toBeTruthy();
  });

  it("hides the album line and keeps mt-3 on the artist subtitle when album is blank", () => {
    playerStore.currentSong = { ...song, album: "   ", originalyear: 2015 };
    const { getByText, queryByText } = render(ImmersiveCover);
    expect(queryByText(/2015/)).toBeNull();
    expect(getByText("Synthwave Collective").className).toContain("mt-3");
  });
});
