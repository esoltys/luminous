import { describe, expect, it } from "vitest";
import type { DeviceProfile } from "../../types";
import { DEVICE_FOLDER_PRESETS } from "../../utils/organizePresets";
import {
  conversionWarning,
  deviceFolderLayoutStatus,
  deviceSyncSettingsStatus,
  type ConversionTarget,
} from "./deviceSyncStatus";

// Echoes the key and its params, so each test sees which string was picked and with what.
const t = (key: string, params?: Record<string, string>) =>
  params ? `${key}(${Object.values(params).join("|")})` : key;
const size = (bytes: number) => `${bytes / 1e9} GB`;

function profile(
  overrides: {
    mode?: DeviceProfile["convert"]["mode"];
    folderTemplate?: string;
    playlistFormat?: DeviceProfile["layout"]["playlistFormat"];
    reserveBytes?: number;
  } = {},
): DeviceProfile {
  return {
    nickname: null,
    icon: null,
    color: null,
    musicPath: "Music",
    playlistsPath: "",
    reserveBytes: overrides.reserveBytes ?? 0,
    supportedFormats: [],
    maxSampleRate: 48000,
    maxBitDepth: 16,
    convert: {
      mode: overrides.mode ?? "unsupported",
      format: "aac",
      bitrateKbps: 192,
      maxArtPx: null,
    },
    layout: {
      folderTemplate: overrides.folderTemplate ?? "%artist/%title",
      playlistFormat: overrides.playlistFormat ?? "m3u8",
      pathSeparator: "slash",
      folderArt: "none",
    },
  };
}

const plays: ConversionTarget = {
  substituted: false,
  devicePlays: true,
  format: "aac",
  bitrateKbps: 192,
};

describe("deviceSyncSettingsStatus", () => {
  it("summarises conversion when needed and playlist files", () => {
    expect(deviceSyncSettingsStatus(t, profile(), plays, "R1", size)).toEqual({
      kind: "ok",
      text: "devices.statusConvertsWhenNeeded(AAC 192) · M3U8",
    });
  });

  it("says when conversion also saves space", () => {
    expect(
      deviceSyncSettingsStatus(t, profile({ mode: "saveSpace" }), plays, "R1", size).text,
    ).toBe("devices.statusConvertsToSaveSpace(AAC 192) · M3U8");
  });

  it("says files are copied as is when nothing is converted", () => {
    expect(deviceSyncSettingsStatus(t, profile({ mode: "never" }), plays, "R1", size).text).toBe(
      "devices.statusCopyAsIs · M3U8",
    );
  });

  it("names no playlist files and the space kept free", () => {
    expect(
      deviceSyncSettingsStatus(
        t,
        profile({ playlistFormat: "none", reserveBytes: 2e9 }),
        plays,
        "R1",
        size,
      ).text,
    ).toBe(
      "devices.statusConvertsWhenNeeded(AAC 192) · devices.playlistFormat.none · devices.statusKeptFree(2 GB)",
    );
  });

  it("summarises while the conversion target is still loading", () => {
    expect(deviceSyncSettingsStatus(t, profile(), null, "R1", size).kind).toBe("ok");
  });

  it("needs attention when the chosen format is substituted", () => {
    const opus: ConversionTarget = {
      ...plays,
      substituted: true,
      format: "opus",
      bitrateKbps: 160,
    };
    expect(deviceSyncSettingsStatus(t, profile(), opus, "R1", size)).toEqual({
      kind: "attention",
      text: "devices.convertSubstituted(AAC|Opus 160)",
    });
  });

  it("needs attention when the device may not play the converted files", () => {
    expect(
      deviceSyncSettingsStatus(t, profile(), { ...plays, devicePlays: false }, "R1", size),
    ).toEqual({ kind: "attention", text: "devices.convertDeviceMayNotPlay(R1|AAC)" });
  });
});

describe("conversionWarning", () => {
  it("never warns when nothing is converted", () => {
    expect(
      conversionWarning(t, profile({ mode: "never" }), { ...plays, devicePlays: false }, "R1"),
    ).toBeNull();
  });

  it("has nothing to warn about while the target loads", () => {
    expect(conversionWarning(t, profile(), null, "R1")).toBeNull();
  });
});

describe("deviceFolderLayoutStatus", () => {
  it("names the built-in preset when the template matches Default or Alternative", () => {
    expect(
      deviceFolderLayoutStatus(t, profile({ folderTemplate: DEVICE_FOLDER_PRESETS[0].template })),
    ).toEqual({ kind: "ok", text: "organizer.presetDefault" });
    expect(
      deviceFolderLayoutStatus(t, profile({ folderTemplate: DEVICE_FOLDER_PRESETS[1].template })),
    ).toEqual({ kind: "ok", text: "organizer.presetAlternative" });
  });

  it("shows the custom template when it does not match a built-in preset", () => {
    expect(deviceFolderLayoutStatus(t, profile({ folderTemplate: "%artist/%title" }))).toEqual({
      kind: "ok",
      text: "%artist/%title",
    });
  });
});
