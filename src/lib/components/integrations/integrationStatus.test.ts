import { describe, it, expect } from "vitest";
import {
  blockedMetadataStatus,
  discordStatus,
  fanartStatus,
  ffmpegStatus,
  lastfmStatus,
  listenbrainzStatus,
  musicbrainzStatus,
  offlineStatus,
  onedriveStatus,
  picardStatus,
} from "./integrationStatus";

// Echoes the key and parameters so each row asserts which message it picked.
const t = (key: string, params?: Record<string, string>) =>
  params && Object.keys(params).length ? `${key}:${Object.values(params).join(",")}` : key;

const ok = (text: string) => ({ kind: "ok", text });
const off = (text: string) => ({ kind: "off", text });
const attention = (text: string) => ({ kind: "attention", text });

describe("integration card status", () => {
  it("reads Offline for the online cards", () => {
    expect(offlineStatus(t)).toEqual(off("settings.offlineLabel"));
  });

  describe("ListenBrainz", () => {
    it("is connected with a username", () => {
      expect(listenbrainzStatus(t, "eric")).toEqual(ok("settingsCards.connectedAs:eric"));
    });
    it("is not connected without one", () => {
      expect(listenbrainzStatus(t, null)).toEqual(off("settingsCards.notConnected"));
    });
  });

  describe("Last.fm", () => {
    const base = { username: null, credentialsConfigured: false, pendingToken: null };
    it("is connected with a username and a key", () => {
      expect(lastfmStatus(t, { ...base, username: "fan", credentialsConfigured: true })).toEqual(
        ok("settingsCards.connectedAs:fan"),
      );
    });
    it("needs an API key when connected without one", () => {
      expect(lastfmStatus(t, { ...base, username: "fan" })).toEqual(
        attention("settingsCards.needsApiKey"),
      );
    });
    it("waits for authorization with a pending token", () => {
      expect(lastfmStatus(t, { ...base, pendingToken: "tok" })).toEqual(
        attention("settingsCards.awaitingAuth"),
      );
    });
    it("is not connected otherwise", () => {
      expect(lastfmStatus(t, base)).toEqual(off("settingsCards.notConnected"));
    });
  });

  describe("MusicBrainz", () => {
    it("is connected when logged in", () => {
      expect(musicbrainzStatus(t, { isLoggedIn: true, username: "mb" })).toEqual(
        ok("settingsCards.connectedAs:mb"),
      );
    });
    it("is not connected when logged out", () => {
      expect(musicbrainzStatus(t, { isLoggedIn: false, username: null })).toEqual(
        off("settingsCards.notConnected"),
      );
    });
  });

  describe("fanart.tv", () => {
    const none = { has_custom_key: false, has_env_key: false, has_build_key: false };
    it("prefers the user's own key", () => {
      expect(
        fanartStatus(t, { has_custom_key: true, has_env_key: true, has_build_key: true }),
      ).toEqual(ok("settingsCards.usingOwnKey"));
    });
    it("then the environment key", () => {
      expect(fanartStatus(t, { ...none, has_env_key: true, has_build_key: true })).toEqual(
        ok("settingsCards.usingEnvKey"),
      );
    });
    it("then the build key", () => {
      expect(fanartStatus(t, { ...none, has_build_key: true })).toEqual(
        ok("settingsCards.usingDefaultKey"),
      );
    });
    it("needs attention with no key", () => {
      expect(fanartStatus(t, none)).toEqual(attention("settingsCards.noApiKey"));
    });
  });

  describe("Discord", () => {
    it("is Off when disabled, whatever Discord is doing", () => {
      expect(discordStatus(t, { enabled: false, status: "connected" })).toEqual(off("common.off"));
    });
    it("is connected when enabled and connected", () => {
      expect(discordStatus(t, { enabled: true, status: "connected" })).toEqual(
        ok("discord.statusConnected"),
      );
    });
    it("needs attention when Discord is not running", () => {
      expect(discordStatus(t, { enabled: true, status: "not_running" })).toEqual(
        attention("discord.statusNotRunning"),
      );
    });
    it("is disconnected when enabled but not connected", () => {
      expect(discordStatus(t, { enabled: true, status: "disconnected" })).toEqual(
        off("discord.statusDisconnected"),
      );
    });
  });

  describe("Picard", () => {
    it("is found or needs attention", () => {
      expect(picardStatus(t, true)).toEqual(ok("settingsCards.found"));
      expect(picardStatus(t, false)).toEqual(attention("settingsCards.notFound"));
    });
  });

  describe("OneDrive", () => {
    it("is connected with display name or email", () => {
      expect(
        onedriveStatus(t, { signedIn: true, displayName: "Eric", email: "eric@example.com" }),
      ).toEqual(ok("settingsCards.connectedAs:Eric"));
      expect(
        onedriveStatus(t, { signedIn: true, displayName: null, email: "eric@example.com" }),
      ).toEqual(ok("settingsCards.connectedAs:eric@example.com"));
      expect(onedriveStatus(t, { signedIn: true, displayName: null, email: null })).toEqual(
        ok("onedrive.statusConnected"),
      );
    });
    it("is not connected when signed out", () => {
      expect(onedriveStatus(t, { signedIn: false, displayName: null, email: null })).toEqual(
        off("settingsCards.notConnected"),
      );
    });
  });

  describe("FFmpeg", () => {
    it("shows the version when known", () => {
      expect(ffmpegStatus(t, { available: true, version: "7.1" })).toEqual(
        ok("settingsCards.version:7.1"),
      );
    });
    it("is Found without a version", () => {
      expect(ffmpegStatus(t, { available: true, version: null })).toEqual(
        ok("settingsCards.found"),
      );
    });
    it("needs attention when missing", () => {
      expect(ffmpegStatus(t, { available: false, version: "7.1" })).toEqual(
        attention("settingsCards.notFound"),
      );
    });
  });

  describe("blockedMetadataStatus", () => {
    const p = (key: string, count: number) => `${key}:${count}`;
    it("is off when nothing is blocked", () => {
      expect(blockedMetadataStatus(t, p, 0)).toEqual(off("settingsCards.noneBlocked"));
    });
    it("counts the blocked matches", () => {
      expect(blockedMetadataStatus(t, p, 3)).toEqual(ok("settingsCards.blockedCount:3"));
    });
  });
});
