/** The pattern Organize uses until the user picks another. Mirrors `organizer.rs`. */
export const DEFAULT_ORGANIZE_TEMPLATE = "%albumartist/{%year - }{%album/}{%disc-}{%track }%title";

/**
 * One level of the path a preset produces, described in words for people who
 * never read pattern syntax. `optional` marks a level that only some songs get,
 * such as a disc folder that exists only for multi-disc albums.
 */
interface TemplateOutlineRow {
  kind: "folder" | "file";
  labelKey: string;
  optional?: boolean;
}

export interface TemplatePreset {
  id: "default" | "alternative";
  labelKey: string;
  template: string;
  /** Folder rows from outermost in, then exactly one file row. Kept in step with `template` by organizePresets.test.ts. */
  outline: readonly TemplateOutlineRow[];
}

/** The built-in Organize presets, in the order their cards appear. */
export const ORGANIZE_PRESETS: readonly TemplatePreset[] = [
  {
    id: "default",
    labelKey: "organizer.presetDefault",
    template: DEFAULT_ORGANIZE_TEMPLATE,
    outline: [
      { kind: "folder", labelKey: "organizer.outlineAlbumArtist" },
      { kind: "folder", labelKey: "organizer.outlineYearAlbum" },
      { kind: "file", labelKey: "organizer.outlineTrackTitle" },
    ],
  },
  {
    id: "alternative",
    labelKey: "organizer.presetAlternative",
    template: "%artist/%album (%year)/{CD %disc/}{%track-}%artist-%title",
    outline: [
      { kind: "folder", labelKey: "organizer.outlineArtist" },
      { kind: "folder", labelKey: "organizer.outlineAlbumYear" },
      { kind: "folder", labelKey: "organizer.outlineDiscFolder", optional: true },
      { kind: "file", labelKey: "organizer.outlineTrackArtistTitle" },
    ],
  },
];

/** The built-in folder layout presets for portable devices, in the order their cards appear. */
export const DEVICE_FOLDER_PRESETS: readonly TemplatePreset[] = [
  {
    id: "default",
    labelKey: "organizer.presetDefault",
    template: DEFAULT_ORGANIZE_TEMPLATE,
    outline: [
      { kind: "folder", labelKey: "organizer.outlineAlbumArtist" },
      { kind: "folder", labelKey: "organizer.outlineYearAlbum" },
      { kind: "file", labelKey: "organizer.outlineTrackTitle" },
    ],
  },
  {
    id: "alternative",
    labelKey: "organizer.presetAlternative",
    template: "%albumartist/{%album/}{%disc-}{%track }%title",
    outline: [
      { kind: "folder", labelKey: "organizer.outlineAlbumArtist" },
      { kind: "folder", labelKey: "organizer.outlineAlbum" },
      { kind: "file", labelKey: "organizer.outlineTrackTitle" },
    ],
  },
];

/** Returns the built-in preset matching `template`, or `undefined` when custom. */
export function findMatchingPreset(
  presets: readonly TemplatePreset[],
  template: string,
): TemplatePreset | undefined {
  return presets.find((p) => p.template === template);
}
