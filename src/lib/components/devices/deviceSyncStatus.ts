import type { DeviceProfile, TargetFormat } from "../../types";
import { conversionLabel, FORMAT_LABELS } from "../../utils/devices";
import { DEVICE_FOLDER_PRESETS, findMatchingPreset } from "../../utils/organizePresets";
import type { SettingsCardStatus, Translate } from "../settingsCards";

/** What conversion actually uses on this computer (`get_conversion_target`); null while it loads. */
export interface ConversionTarget {
  /** The chosen format isn't available here, so another one is used. */
  substituted: boolean;
  /** The device lists `format` among what it plays. */
  devicePlays: boolean;
  format: TargetFormat;
  bitrateKbps: number;
}

const PLAYLIST_LABELS: Record<
  Exclude<DeviceProfile["layout"]["playlistFormat"], "none">,
  string
> = {
  m3u8: "M3U8",
  m3uAscii: "M3U",
  pls: "PLS",
};

/**
 * The conversion warning for `profile`, or null when there is none: the chosen format isn't
 * available on this computer, or the device may not play what it is converted to. Never a warning
 * when nothing is converted. The Sync settings card and the Conversion section show the same text.
 */
export function conversionWarning(
  t: Translate,
  profile: DeviceProfile,
  conversion: ConversionTarget | null,
  device: string,
): string | null {
  if (profile.convert.mode === "never" || !conversion) return null;
  if (conversion.substituted) {
    return t("devices.convertSubstituted", {
      format: FORMAT_LABELS[profile.convert.format],
      actual: conversionLabel(conversion.format, conversion.bitrateKbps),
    });
  }
  if (!conversion.devicePlays) {
    return t("devices.convertDeviceMayNotPlay", {
      device,
      format: FORMAT_LABELS[conversion.format],
    });
  }
  return null;
}

/**
 * One-line status of a device's Sync settings card, also its modal's subtitle. A conversion
 * warning outranks the summary, because it is what the user has to act on; otherwise the line
 * summarises conversion, playlist files and the space kept free ("AAC 192 when needed · M3U8 ·
 * 2 GB kept free"). `formatSize` renders a byte count as the rest of the device page does.
 */
export function deviceSyncSettingsStatus(
  t: Translate,
  profile: DeviceProfile,
  conversion: ConversionTarget | null,
  device: string,
  formatSize: (bytes: number) => string,
): SettingsCardStatus {
  const warning = conversionWarning(t, profile, conversion, device);
  if (warning) return { kind: "attention", text: warning };

  const { mode, format, bitrateKbps } = profile.convert;
  const target = conversionLabel(format, bitrateKbps);
  const parts = [
    mode === "never"
      ? t("devices.statusCopyAsIs")
      : t(
          mode === "saveSpace"
            ? "devices.statusConvertsToSaveSpace"
            : "devices.statusConvertsWhenNeeded",
          { format: target },
        ),
    profile.layout.playlistFormat === "none"
      ? t("devices.playlistFormat.none")
      : PLAYLIST_LABELS[profile.layout.playlistFormat],
  ];
  if (profile.reserveBytes > 0) {
    parts.push(t("devices.statusKeptFree", { size: formatSize(profile.reserveBytes) }));
  }
  return { kind: "ok", text: parts.join(" · ") };
}

/**
 * One-line status of a device's Folders on the device card, also its modal's subtitle.
 * Shows the built-in preset name when the pattern matches one, or the custom pattern itself.
 */
export function deviceFolderLayoutStatus(t: Translate, profile: DeviceProfile): SettingsCardStatus {
  const matched = findMatchingPreset(DEVICE_FOLDER_PRESETS, profile.layout.folderTemplate);
  return {
    kind: "ok",
    text: matched ? t(matched.labelKey) : profile.layout.folderTemplate,
  };
}
