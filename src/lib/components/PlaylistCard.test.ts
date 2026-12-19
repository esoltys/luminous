import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import PlaylistCard from "./PlaylistCard.svelte";
import type { Playlist } from "../types";

const base: Playlist = {
  id: 7,
  name: "Road Trip",
  dynamic_enabled: false,
  created: 1700000000,
  updated: 1700000000,
  track_count: 0,
  is_queue: false,
  kind: "custom",
};

describe("PlaylistCard corner glyph (#2280, #3009)", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockResolvedValue([]);
  });

  it("marks a playlist kept in sync with a file and names the file", () => {
    render(PlaylistCard, {
      props: { playlist: { ...base, source_path: "/music/Road Trip.m3u" }, onclick: () => {} },
    });
    expect(screen.getByTitle("Kept in sync with /music/Road Trip.m3u")).toBeTruthy();
    expect(screen.queryByText("File")).toBeNull();
  });

  it("says when the playlist and its file are in conflict", () => {
    render(PlaylistCard, {
      props: {
        playlist: { ...base, source_path: "/music/Road Trip.m3u", source_conflict: true },
        onclick: () => {},
      },
    });
    expect(screen.getByTitle(/Changed in Luminous/)).toBeTruthy();
  });

  it("keeps the kind glyph on a playlist that lives only in Luminous, with no chips", () => {
    render(PlaylistCard, { props: { playlist: base, onclick: () => {} } });
    expect(screen.queryByTestId("playlist-corner-glyph")).toBeNull();
    expect(screen.queryByText("Smart")).toBeNull();
  });

  it("shows no Smart chip on a smart playlist", () => {
    render(PlaylistCard, {
      props: { playlist: { ...base, kind: "smart", dynamic_enabled: true }, onclick: () => {} },
    });
    expect(screen.queryByText("Smart")).toBeNull();
  });

  it("puts a radio glyph on custom station lists and a broadcast glyph on smart ones", () => {
    const custom = render(PlaylistCard, {
      props: { playlist: { ...base, kind: "station_list" }, onclick: () => {} },
    });
    const customSvg = custom.getByTestId("playlist-corner-glyph").innerHTML;
    custom.unmount();
    const smart = render(PlaylistCard, {
      props: {
        playlist: { ...base, kind: "station_list", dynamic_enabled: true },
        onclick: () => {},
      },
    });
    expect(smart.getByTestId("playlist-corner-glyph").innerHTML).not.toBe(customSvg);
  });

  it("omits Make Active on a file-backed station_list while keeping its File glyph", () => {
    render(PlaylistCard, {
      props: {
        playlist: {
          ...base,
          kind: "station_list",
          source_path: "/music/soma_fm.m3u",
          track_count: 43,
        },
        onclick: () => {},
      },
    });
    expect(screen.getByTitle("Kept in sync with /music/soma_fm.m3u")).toBeTruthy();
    expect(screen.getByText("43 stations")).toBeTruthy();
    expect(screen.queryByTitle("Make active")).toBeNull();
  });

  it("shows Make Active on a custom playlist unless the host turns it off (#3009)", () => {
    const shown = render(PlaylistCard, { props: { playlist: base, onclick: () => {} } });
    expect(shown.getByTitle("Make active")).toBeTruthy();
    shown.unmount();
    render(PlaylistCard, {
      props: { playlist: base, onclick: () => {}, showMakeActive: false },
    });
    expect(screen.queryByTitle("Make active")).toBeNull();
  });
});
