import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, screen, within } from "@testing-library/svelte";
import { tick } from "svelte";
import SettingsIntegrations from "./SettingsIntegrations.svelte";
import { ffmpegStore } from "../stores/ffmpeg.svelte";
import { scrobblerStore } from "../stores/scrobbler.svelte";
import { prefs } from "../stores/prefs.svelte";
import { invoke } from "@tauri-apps/api/core";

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
    if (cmd === "get_discord_status") {
      return Promise.resolve("connected");
    }
    if (cmd === "get_scrobble_cache_status") {
      return Promise.resolve({
        pending_count: 0,
        last_error: null,
        last_attempt: null,
      });
    }
    if (cmd === "get_all_app_settings") {
      return Promise.resolve({});
    }
    if (cmd === "get_picard_path") {
      return Promise.resolve(null);
    }
    if (cmd === "get_ffmpeg_status") {
      return Promise.resolve({ available: false, path: null, version: null });
    }
    if (cmd === "has_fanart_env_key") {
      return Promise.resolve(false);
    }
    if (cmd === "get_fanart_key_status") {
      return Promise.resolve({
        has_env_key: false,
        has_build_key: false,
        has_custom_key: false,
      });
    }
    if (cmd === "onedrive_status") {
      return Promise.resolve({
        signedIn: false,
        displayName: null,
        email: null,
        grantedScopes: [],
        clientConfigured: true,
      });
    }
    return Promise.resolve(null);
  }),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn().mockResolvedValue(null),
}));

async function openCard(name: string) {
  await fireEvent.click(await screen.findByRole("button", { name: `${name} settings…` }));
}

const ONLINE_CARDS = [
  "ListenBrainz",
  "Last.fm",
  "MusicBrainz",
  "fanart.tv",
  "Discord",
  "Microsoft OneDrive",
];
const LOCAL_CARDS = ["MusicBrainz Picard", "FFmpeg"];

describe("SettingsIntegrations.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    prefs.onlineEnabled = true;
    scrobblerStore.username = null;
    scrobblerStore.token = "";
    scrobblerStore.enabled = false;
    scrobblerStore.lastfmUsername = null;
    scrobblerStore.lastfmEnabled = false;
    scrobblerStore.lastfmPendingToken = null;
  });

  it("renders the Online services and Local tools sections with all seven cards", async () => {
    const { findByText } = render(SettingsIntegrations);

    expect(await findByText("Online services")).toBeInTheDocument();
    expect(await findByText("Local tools")).toBeInTheDocument();
    for (const name of [...ONLINE_CARDS, ...LOCAL_CARDS]) {
      expect(await screen.findByRole("button", { name: `${name} settings…` })).toBeEnabled();
    }
  });

  it("disables the online cards but not the local tools when Offline (#1398)", async () => {
    prefs.onlineEnabled = false;
    render(SettingsIntegrations);

    for (const name of ONLINE_CARDS) {
      expect(await screen.findByRole("button", { name: `${name} settings…` })).toBeDisabled();
    }
    for (const name of LOCAL_CARDS) {
      expect(await screen.findByRole("button", { name: `${name} settings…` })).toBeEnabled();
    }
    expect((await screen.findAllByText("Offline")).length).toBeGreaterThanOrEqual(5);
  });

  it("closes an open online integration when the app goes Offline", async () => {
    render(SettingsIntegrations);
    await openCard("Discord");
    expect(await screen.findByLabelText("Enable Discord Rich Presence")).toBeInTheDocument();

    prefs.onlineEnabled = false;
    await tick();
    expect(screen.queryByLabelText("Enable Discord Rich Presence")).not.toBeInTheDocument();
  });

  it("shows each connected account on its card", async () => {
    scrobblerStore.username = "lb_user";
    render(SettingsIntegrations);
    expect(await screen.findByText("Connected as lb_user")).toBeInTheDocument();
  });

  it("opens the Blocked online metadata list from its card in the Metadata section", async () => {
    render(SettingsIntegrations);

    expect(await screen.findByText("Metadata")).toBeInTheDocument();
    expect(await screen.findByText("None blocked")).toBeInTheDocument();
    await openCard("Blocked online metadata");

    expect(await screen.findByText("No blocked metadata matches.")).toBeInTheDocument();
  });

  it("keeps the Blocked online metadata card usable while Offline", async () => {
    prefs.onlineEnabled = false;
    render(SettingsIntegrations);

    expect(
      await screen.findByRole("button", { name: "Blocked online metadata settings…" }),
    ).toBeEnabled();
  });

  it("counts blocked matches on the card and refreshes it after the modal closes", async () => {
    const core = await import("@tauri-apps/api/core");
    let rejections = [
      { id: 1, kind: "artist", key: "a" },
      { id: 2, kind: "album", key: "b" },
    ];
    // Only the rejection list changes; every other command keeps the file-level mock.
    const base = vi.mocked(core.invoke).getMockImplementation()!;
    vi.mocked(core.invoke).mockImplementation((cmd: string, args?: unknown) =>
      cmd === "list_metadata_rejections" ? Promise.resolve(rejections) : base(cmd, args as never),
    );
    render(SettingsIntegrations);
    expect(await screen.findByText("2 blocked")).toBeInTheDocument();

    await openCard("Blocked online metadata");
    await screen.findByRole("dialog");
    // The backend drops one while the dialog is open; the card reads it back on close.
    rejections = rejections.slice(1);
    await fireEvent.keyDown(document, { key: "Escape" });

    expect(await screen.findByText("1 blocked")).toBeInTheDocument();
    vi.mocked(core.invoke).mockImplementation(base);
  });

  it("persists the master toggle through set_online_enabled", async () => {
    const core = await import("@tauri-apps/api/core");
    const { findByRole } = render(SettingsIntegrations);

    await fireEvent.click(await findByRole("switch", { name: "Online services" }));

    expect(core.invoke).toHaveBeenCalledWith("set_online_enabled", { enabled: false });
  });

  it("shows the fanart.tv env key badge only when has_fanart_env_key is true", async () => {
    const core = await import("@tauri-apps/api/core");
    vi.mocked(core.invoke).mockImplementation((cmd: string) => {
      if (cmd === "has_fanart_env_key") return Promise.resolve(true);
      if (cmd === "get_fanart_key_status") {
        return Promise.resolve({
          has_env_key: true,
          has_build_key: false,
          has_custom_key: false,
        });
      }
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
        return Promise.resolve({ pending_count: 0, last_error: null, last_attempt: null });
      }
      if (cmd === "get_all_app_settings") return Promise.resolve({});
      return Promise.resolve(null);
    });

    const { findByText } = render(SettingsIntegrations);
    await openCard("fanart.tv");
    expect(
      await findByText(/found in the FANART_API_KEY environment variable/),
    ).toBeInTheDocument();
  });

  it("shows the Luminous default key badge when has_build_key is true and no custom key is set", async () => {
    const core = await import("@tauri-apps/api/core");
    prefs.fanartApiKey = "";
    vi.mocked(core.invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_fanart_key_status") {
        return Promise.resolve({
          has_env_key: false,
          has_build_key: true,
          has_custom_key: false,
        });
      }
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
        return Promise.resolve({ pending_count: 0, last_error: null, last_attempt: null });
      }
      if (cmd === "get_all_app_settings") return Promise.resolve({});
      return Promise.resolve(null);
    });

    const { findByText } = render(SettingsIntegrations);
    await openCard("fanart.tv");
    expect(await findByText(/Using Luminous default fanart.tv key/)).toBeInTheDocument();
  });

  it("shows personal key badge and Revert to Default button when custom key is set", async () => {
    const core = await import("@tauri-apps/api/core");
    prefs.fanartApiKey = "my-custom-key";
    vi.mocked(core.invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_fanart_key_status") {
        return Promise.resolve({
          has_env_key: false,
          has_build_key: true,
          has_custom_key: true,
        });
      }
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
        return Promise.resolve({ pending_count: 0, last_error: null, last_attempt: null });
      }
      if (cmd === "get_all_app_settings") return Promise.resolve({});
      if (cmd === "set_app_setting") return Promise.resolve();
      return Promise.resolve(null);
    });

    const { findByText, getByRole } = render(SettingsIntegrations);
    await openCard("fanart.tv");
    expect(await findByText("Using your personal API key")).toBeInTheDocument();

    const revertBtn = getByRole("button", { name: "Revert to default" });
    expect(revertBtn).toBeInTheDocument();

    await fireEvent.click(revertBtn);
    expect(prefs.fanartApiKey).toBe("");
  });

  it("toggles Discord Rich Presence and shows sub-options when enabled", async () => {
    scrobblerStore.discordEnabled = false;

    const { getByLabelText, findByText, queryByText } = render(SettingsIntegrations);
    await openCard("Discord");

    const toggle = getByLabelText("Enable Discord Rich Presence");
    expect(toggle).toBeInTheDocument();
    expect(toggle).not.toBeChecked();

    await fireEvent.click(toggle);
    await tick();

    expect(scrobblerStore.discordEnabled).toBe(true);
    expect(await findByText("Show album name")).toBeInTheDocument();
    expect(await findByText("Show elapsed and remaining time")).toBeInTheDocument();
    expect(queryByText("1548913001715990610")).not.toBeInTheDocument();
  });

  it("shows the Discord status line and puts the sub-options in an inset", async () => {
    scrobblerStore.discordEnabled = true;
    scrobblerStore.discordStatus = "not_running";

    render(SettingsIntegrations);
    await openCard("Discord");

    const line = (await screen.findAllByText("Discord desktop app not detected")).find((el) =>
      el.closest("[data-status-kind]"),
    );
    expect(line?.closest("[data-status-kind]")).toHaveAttribute("data-status-kind", "attention");
    expect(screen.getByText("Show album name").closest(".settings-inset")).not.toBeNull();
    expect(screen.getByRole("button", { name: /discord connection/i })).toBeInTheDocument();
  });

  it("closes only the MusicBrainz login modal on Escape, returning focus to Connect", async () => {
    render(SettingsIntegrations);
    await openCard("MusicBrainz");

    const connect = await screen.findByRole("button", { name: "Log in with MusicBrainz" });
    connect.focus(); // a real click focuses the button; fireEvent does not
    await fireEvent.click(connect);
    expect(await screen.findAllByRole("dialog")).toHaveLength(2);

    await fireEvent.keyDown(document, { key: "Escape" });
    await tick();

    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Log in with MusicBrainz" })).toBeInTheDocument();
    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "Log in with MusicBrainz" }),
    );
  });

  it("hides Enable toggle until user token is validated, then enables scrobbling", async () => {
    scrobblerStore.username = null;
    scrobblerStore.enabled = false;

    const { findByText, findByLabelText, queryByLabelText, getByLabelText } =
      render(SettingsIntegrations);
    await openCard("ListenBrainz");

    await findByLabelText("User token");
    expect(queryByLabelText("Enable ListenBrainz scrobbling")).not.toBeInTheDocument();

    // Simulate successful token validation
    scrobblerStore.username = "test_user";
    await tick();
    const toggle = getByLabelText("Enable ListenBrainz scrobbling");
    expect(toggle).toBeInTheDocument();

    await fireEvent.click(toggle);
    await tick();
    expect(scrobblerStore.enabled).toBe(true);
    expect(await findByText("Synchronize song ratings")).toBeInTheDocument();
    expect(queryByLabelText("Send now playing status")).not.toBeInTheDocument();
    expect(queryByLabelText("Pause all scrobbling")).not.toBeInTheDocument();
  });

  it("renders the Picard logo in its detail modal", async () => {
    render(SettingsIntegrations);
    await openCard("MusicBrainz Picard");

    await screen.findByRole("dialog");
    expect(document.body.querySelector('[role=dialog] img[src="/picard-icon.png"]')).not.toBeNull();
  });

  it("renders the ListenBrainz logo in its detail modal header", async () => {
    render(SettingsIntegrations);
    await openCard("ListenBrainz");

    await screen.findByRole("dialog");
    expect(
      document.body.querySelector('[role=dialog] img[src="/listenbrainz-icon.png"]'),
    ).not.toBeNull();
  });

  it("toggles the Missing MusicBrainz ID auto-playlist setting", async () => {
    const { getByLabelText } = render(SettingsIntegrations);
    await openCard("MusicBrainz Picard");

    const toggle = getByLabelText(/Missing MusicBrainz ID/i);
    expect(toggle).toBeInTheDocument();
    expect(toggle).not.toBeChecked();

    await fireEvent.click(toggle);
    await tick();
    expect(toggle).toBeChecked();
  });

  it("handles Last.fm connection flow and toggle states", async () => {
    scrobblerStore.lastfmUsername = null;
    scrobblerStore.lastfmEnabled = false;
    scrobblerStore.lastfmPendingToken = null;

    const { findByRole, getByRole, queryByRole, findByText } = render(SettingsIntegrations);
    await openCard("Last.fm");

    // Initial disconnected state: "Connect Last.fm" button is present
    const connectBtn = await findByRole("button", { name: "Connect Last.fm" });
    expect(connectBtn).toBeInTheDocument();

    // Pending browser auth state
    scrobblerStore.lastfmPendingToken = "temp-token";
    await tick();
    expect(await findByText("Waiting for authorization in browser")).toBeInTheDocument();
    expect(getByRole("button", { name: "Finish login" })).toBeInTheDocument();

    // Connected state
    scrobblerStore.lastfmPendingToken = null;
    scrobblerStore.lastfmUsername = "lastfm_fan";
    scrobblerStore.lastfmEnabled = true;
    await tick();

    expect(await findByText("lastfm_fan")).toBeInTheDocument();
    expect(getByRole("button", { name: "Disconnect" })).toBeInTheDocument();
    expect(getByRole("switch", { name: "Enable Last.fm scrobbling" })).toBeInTheDocument();
  });

  describe("Last.fm API credentials (#2165)", () => {
    beforeEach(() => {
      scrobblerStore.lastfmApiKey = "";
      scrobblerStore.lastfmApiSecret = "";
      scrobblerStore.lastfmCredentialsConfigured = false;
      scrobblerStore.lastfmCredentialsError = null;
    });

    it("cannot connect until the user has saved their own key", async () => {
      const { findByRole } = render(SettingsIntegrations);
      await openCard("Last.fm");
      const connect = await findByRole("button", { name: "Connect Last.fm" });
      expect(connect).toBeDisabled();

      scrobblerStore.lastfmApiKey = "my-key";
      scrobblerStore.lastfmApiSecret = "my-secret";
      scrobblerStore.lastfmCredentialsConfigured = true;
      await tick();
      expect(connect).toBeEnabled();
    });

    it("saves the entered key and secret explicitly, not on every keystroke", async () => {
      const { findByLabelText, findByRole } = render(SettingsIntegrations);
      await openCard("Last.fm");
      const keyInput = await findByLabelText("Last.fm API key");
      const secretInput = await findByLabelText("Last.fm shared secret");
      const save = await findByRole("button", { name: "Save key" });
      expect(save).toBeDisabled();

      await fireEvent.input(keyInput, { target: { value: "  my-key " } });
      await fireEvent.input(secretInput, { target: { value: "my-secret" } });
      await tick();
      expect(invoke).not.toHaveBeenCalledWith("set_lastfm_credentials", expect.anything());
      expect(save).toBeEnabled();

      await fireEvent.click(save);
      expect(invoke).toHaveBeenCalledWith("set_lastfm_credentials", {
        apiKey: "  my-key ",
        apiSecret: "my-secret",
      });
    });

    it("warns, and offers the form, when connected without any key", async () => {
      scrobblerStore.lastfmUsername = "old_session";
      scrobblerStore.lastfmEnabled = true;
      const { findByText, findByLabelText, queryByText, queryByLabelText } =
        render(SettingsIntegrations);
      await openCard("Last.fm");
      expect(await findByText(/no API key is set/)).toBeInTheDocument();
      expect(await findByLabelText("Last.fm API key")).toBeInTheDocument();

      scrobblerStore.lastfmCredentialsConfigured = true;
      await tick();
      expect(queryByText(/no API key is set/)).not.toBeInTheDocument();
      expect(queryByLabelText("Last.fm API key")).not.toBeInTheDocument();
    });

    it("keeps Connect disabled while the form holds unsaved changes", async () => {
      scrobblerStore.lastfmCredentialsConfigured = true;
      const { findByLabelText, findByRole } = render(SettingsIntegrations);
      await openCard("Last.fm");
      const connect = await findByRole("button", { name: "Connect Last.fm" });
      expect(connect).toBeEnabled();

      await fireEvent.input(await findByLabelText("Last.fm API key"), {
        target: { value: "changed" },
      });
      await tick();
      expect(connect).toBeDisabled();
    });
  });

  it("renders FFmpeg integration card, displays version, and saves custom path", async () => {
    ffmpegStore.available = true;
    ffmpegStore.path = "/usr/bin/ffmpeg";
    ffmpegStore.version = "7.1";

    render(SettingsIntegrations);
    await openCard("FFmpeg");
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getAllByText("Version 7.1").length).toBeGreaterThan(0);
    expect(dialog.getByText("/usr/bin/ffmpeg")).toBeInTheDocument();

    const input = document.querySelector("#ffmpeg-custom-path-input") as HTMLInputElement;
    expect(input).toBeInTheDocument();
    await fireEvent.input(input, { target: { value: "C:\\ffmpeg\\bin\\ffmpeg.exe" } });
    await fireEvent.change(input, { target: { value: "C:\\ffmpeg\\bin\\ffmpeg.exe" } });
    await tick();

    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "ffmpeg_path",
      value: "C:\\ffmpeg\\bin\\ffmpeg.exe",
    });
  });

  it("opens the Microsoft OneDrive panel and invokes sign-in", async () => {
    render(SettingsIntegrations);
    const card = await screen.findByRole("button", { name: "Microsoft OneDrive settings…" });
    // Only the OneDrive card carries the Preview badge.
    expect(screen.getAllByText("Preview")).toHaveLength(1);
    await fireEvent.click(card);
    const dialog = within(await screen.findByRole("dialog"));
    // The card's Preview badge repeats beside the dialog title.
    expect(dialog.getByRole("heading", { name: "Microsoft OneDrive" })).toBeInTheDocument();
    expect(dialog.getByText("Preview")).toBeInTheDocument();
    expect(dialog.getByText("Not signed in")).toBeInTheDocument();

    await fireEvent.click(dialog.getByRole("button", { name: "Sign in" }));
    expect(invoke).toHaveBeenCalledWith("onedrive_sign_in");
  });
});
