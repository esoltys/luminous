import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import MusicBrainzProfilePopover from "./MusicBrainzProfilePopover.svelte";
import { musicbrainzStore } from "../stores/musicbrainz.svelte";
import { scrobblerStore } from "../stores/scrobbler.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { openExternalUrl } from "../utils/openExternalUrl";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => {
    if (cmd === "get_scrobbler_settings") {
      return Promise.resolve({
        listenbrainz_enabled: false,
        listenbrainz_token: "",
        listenbrainz_username: null,
        scrobble_now_playing: true,
        scrobble_ratings: true,
        scrobble_paused: false,
        min_duration_secs: 30,
        discord_enabled: false,
        discord_client_id: "1548913001715990610",
        discord_show_album: true,
        discord_show_time: true,
      });
    }
    if (cmd === "get_scrobble_cache_status") {
      return Promise.resolve({
        pending_count: 0,
        last_error: null,
        last_attempt: null,
      });
    }
    return Promise.resolve(null);
  }),
}));

vi.mock("../utils/openExternalUrl", () => ({
  openExternalUrl: vi.fn(),
}));

describe("MusicBrainzProfilePopover.svelte", () => {
  const onClose = vi.fn();
  let anchorEl: HTMLButtonElement;

  beforeEach(() => {
    vi.clearAllMocks();
    anchorEl = document.createElement("button");
    document.body.appendChild(anchorEl);

    musicbrainzStore.username = "test_mb_user";
    musicbrainzStore.email = "test@example.com";
    scrobblerStore.enabled = true;
    scrobblerStore.paused = false;
    scrobblerStore.nowPlayingEnabled = true;
    scrobblerStore.username = "test_lb_user";
  });

  it("has no header row, only the popover's accessible title", () => {
    const { queryByText, queryByTitle, getByRole } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    expect(getByRole("dialog", { name: "Scrobbling" })).toBeInTheDocument();
    expect(queryByText("Scrobbling")).not.toBeInTheDocument();
    expect(queryByTitle("Close")).not.toBeInTheDocument();
    expect(queryByText("test_mb_user")).not.toBeInTheDocument();
    expect(queryByText("test@example.com")).not.toBeInTheDocument();
  });

  it("does not render About MusicBrainz or the small ListenBrainz icon", () => {
    const { queryByText, container } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    expect(queryByText("About MusicBrainz")).not.toBeInTheDocument();
    expect(container.querySelector('img[src="/listenbrainz-icon.png"]')).not.toBeInTheDocument();
  });

  it("pauses and resumes scrobbling with the play/pause button", async () => {
    scrobblerStore.enabled = true;
    scrobblerStore.paused = false;
    const setPausedSpy = vi.spyOn(scrobblerStore, "setPaused").mockResolvedValue(undefined);

    const { getByRole } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    await fireEvent.click(getByRole("button", { name: "Pause all scrobbling" }));
    expect(setPausedSpy).toHaveBeenLastCalledWith(true);

    scrobblerStore.paused = true;
    await tick();
    await fireEvent.click(getByRole("button", { name: "Resume scrobbling" }));
    expect(setPausedSpy).toHaveBeenLastCalledWith(false);
  });

  it("toggles Send now playing status", async () => {
    scrobblerStore.enabled = true;
    scrobblerStore.nowPlayingEnabled = true;
    const setNowPlayingSpy = vi.spyOn(scrobblerStore, "setNowPlayingEnabled");

    const { getByLabelText } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    await fireEvent.click(getByLabelText("Send now playing status"));
    expect(setNowPlayingSpy).toHaveBeenCalledWith(false);
  });

  it("opens ListenBrainz listener profile, Last.fm listener profile, and MusicBrainz editor profile links", async () => {
    scrobblerStore.lastfmUsername = "test_lastfm_user";
    const { getByText } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    const lastfmProfileBtn = getByText("Last.fm listener profile");
    await fireEvent.click(lastfmProfileBtn);
    expect(openExternalUrl).toHaveBeenCalledWith("https://www.last.fm/user/test_lastfm_user");

    const lbProfileBtn = getByText("ListenBrainz listener profile");
    await fireEvent.click(lbProfileBtn);
    expect(openExternalUrl).toHaveBeenCalledWith("https://listenbrainz.org/user/test_lb_user/");

    const mbProfileBtn = getByText("MusicBrainz editor profile");
    await fireEvent.click(mbProfileBtn);
    expect(openExternalUrl).toHaveBeenCalledWith("https://musicbrainz.org/user/test_mb_user");
  });

  it("navigates to integration settings when clicked", async () => {
    const openSettingsSpy = vi.spyOn(navigationStore, "openSettings");

    const { getByText } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    const settingsBtn = getByText("Integration settings");
    await fireEvent.click(settingsBtn);

    expect(openSettingsSpy).toHaveBeenCalledWith("integrations");
    expect(onClose).toHaveBeenCalled();
  });

  it("does not render ambiguous log out button", () => {
    const { queryByText } = render(MusicBrainzProfilePopover, {
      isOpen: true,
      anchorEl,
      onClose,
    });

    expect(queryByText("Log out")).not.toBeInTheDocument();
  });
});
