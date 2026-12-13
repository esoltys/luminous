import type { Component } from "svelte";
import {
  CalendarIcon,
  ClockIcon,
  FileAudioIcon,
  GaugeIcon,
  HeartIcon,
  HourglassIcon,
  PlaylistIcon,
  SparkleIcon,
  StackIcon,
  SunHorizonIcon,
  TagIcon,
  TranslateIcon,
  GlobeHemisphereWestIcon,
  TrendUpIcon,
  WarningIcon,
} from "phosphor-svelte";

export type PlaylistCardThemeKind =
  | "queue"
  | "genre"
  | "decade"
  | "smart"
  /** A user-made playlist or radio station list (not dynamic), including file-backed ones. */
  | "manual"
  | "file"
  | "bpm"
  | "artist_tag"
  | "favourites"
  | "recently_added"
  | "most_played"
  | "history"
  | "missing_metadata"
  | "missing_musicbrainz"
  | "daypart"
  | "language"
  | "country";

/**
 * One entry per playlist kind: the single owner of that kind's icon and colour. Every surface that
 * shows a playlist kind (cards, row cards, detail view, sidebar pins) reads from here so they cannot
 * drift apart.
 */
export interface PlaylistCardTheme {
  /** Phosphor glyph that identifies the kind. */
  icon: Component<any>;
  /** Flat tinted frame (background + border) for the small icon tile on row cards and sidebar pins. */
  tintClass: string;
  /** Gradient/border/shadow classes for the cover-art frame (Tailwind `bg-gradient-to-br {gradientClass}`). */
  gradientClass: string;
  iconColorClass: string;
  badgeColorClass: string;
}

const THEMES: Record<PlaylistCardThemeKind, PlaylistCardTheme> = {
  queue: {
    icon: StackIcon,
    tintClass: "bg-[#3B82F6]/15 border-[#3B82F6]/30",
    gradientClass:
      "from-[#1D4ED8]/25 to-[#3B82F6]/15 border-[#3B82F6]/30 shadow-[0_0_20px_2px_rgba(59,130,246,0.35)]",
    iconColorClass: "text-[#3B82F6]",
    badgeColorClass: "bg-[#1D4ED8] text-white",
  },
  decade: {
    icon: CalendarIcon,
    tintClass: "bg-[#22D3EE]/15 border-[#22D3EE]/30",
    gradientClass:
      "from-[#0891B2]/25 to-[#22D3EE]/15 border-[#22D3EE]/30 shadow-[0_0_20px_2px_rgba(34,211,238,0.35)]",
    iconColorClass: "text-[#22D3EE]",
    badgeColorClass: "bg-[#0891B2] text-white",
  },
  genre: {
    icon: TagIcon,
    tintClass: "bg-[#4ADE80]/15 border-[#4ADE80]/30",
    gradientClass:
      "from-[#16A34A]/25 to-[#4ADE80]/15 border-[#4ADE80]/30 shadow-[0_0_20px_2px_rgba(74,222,128,0.35)]",
    iconColorClass: "text-[#4ADE80]",
    badgeColorClass: "bg-[#16A34A] text-white",
  },
  smart: {
    icon: SparkleIcon,
    tintClass: "bg-[#A855F7]/15 border-[#A855F7]/30",
    gradientClass:
      "from-[#7E22CE]/25 to-[#A855F7]/15 border-[#A855F7]/30 shadow-[0_0_20px_2px_rgba(168,85,247,0.35)]",
    iconColorClass: "text-[#A855F7]",
    badgeColorClass: "bg-[#7E22CE] text-white",
  },
  manual: {
    icon: PlaylistIcon,
    tintClass: "bg-[#C4B5FD]/15 border-[#C4B5FD]/30",
    gradientClass:
      "from-[#7C3AED]/25 to-[#C4B5FD]/15 border-[#C4B5FD]/30 shadow-[0_0_20px_2px_rgba(196,181,253,0.35)]",
    // Deeper than the lavender frame so the glyph stays legible on light themes.
    iconColorClass: "text-[#8B5CF6]",
    badgeColorClass: "bg-[#7C3AED] text-white",
  },
  file: {
    icon: FileAudioIcon,
    tintClass: "bg-[#EC4899]/15 border-[#EC4899]/30",
    gradientClass:
      "from-[#DB2777]/25 to-[#EC4899]/15 border-[#EC4899]/30 shadow-[0_0_20px_2px_rgba(236,72,153,0.35)]",
    iconColorClass: "text-[#EC4899]",
    badgeColorClass: "bg-[#DB2777] text-white",
  },
  bpm: {
    icon: GaugeIcon,
    tintClass: "bg-[#E879F9]/15 border-[#E879F9]/30",
    gradientClass:
      "from-[#C026D3]/25 to-[#E879F9]/15 border-[#E879F9]/30 shadow-[0_0_20px_2px_rgba(232,121,249,0.35)]",
    iconColorClass: "text-[#E879F9]",
    badgeColorClass: "bg-[#C026D3] text-white",
  },
  artist_tag: {
    icon: TagIcon,
    tintClass: "bg-[#A3E635]/15 border-[#A3E635]/30",
    gradientClass:
      "from-[#65A30D]/25 to-[#A3E635]/15 border-[#A3E635]/30 shadow-[0_0_20px_2px_rgba(163,230,53,0.35)]",
    iconColorClass: "text-[#A3E635]",
    badgeColorClass: "bg-[#65A30D] text-white",
  },
  favourites: {
    icon: HeartIcon,
    tintClass: "bg-[#F43F5E]/15 border-[#F43F5E]/30",
    gradientClass:
      "from-[#DB2777]/25 to-[#F43F5E]/15 border-[#F43F5E]/30 shadow-[0_0_20px_2px_rgba(244,63,94,0.35)]",
    iconColorClass: "text-[#F43F5E]",
    badgeColorClass: "bg-[#DB2777] text-white",
  },
  recently_added: {
    icon: ClockIcon,
    tintClass: "bg-[#EAB308]/15 border-[#EAB308]/30",
    gradientClass:
      "from-[#CA8A04]/25 to-[#EAB308]/15 border-[#EAB308]/30 shadow-[0_0_20px_2px_rgba(234,179,8,0.35)]",
    iconColorClass: "text-[#CA8A04]",
    badgeColorClass: "bg-[#CA8A04] text-white",
  },
  most_played: {
    icon: TrendUpIcon,
    tintClass: "bg-[#F97316]/15 border-[#F97316]/30",
    gradientClass:
      "from-[#EA580C]/25 to-[#F97316]/15 border-[#F97316]/30 shadow-[0_0_20px_2px_rgba(249,115,22,0.35)]",
    iconColorClass: "text-[#F97316]",
    badgeColorClass: "bg-[#EA580C] text-white",
  },
  history: {
    icon: HourglassIcon,
    tintClass: "bg-[#93C5FD]/15 border-[#93C5FD]/30",
    gradientClass:
      "from-[#3B82F6]/25 to-[#93C5FD]/15 border-[#93C5FD]/30 shadow-[0_0_20px_2px_rgba(147,197,253,0.35)]",
    iconColorClass: "text-[#60A5FA]",
    badgeColorClass: "bg-[#3B82F6] text-white",
  },
  missing_metadata: {
    icon: WarningIcon,
    tintClass: "bg-[#94A3B8]/15 border-[#94A3B8]/30",
    gradientClass:
      "from-[#475569]/25 to-[#94A3B8]/15 border-[#94A3B8]/30 shadow-[0_0_20px_2px_rgba(148,163,184,0.35)]",
    iconColorClass: "text-[#94A3B8]",
    badgeColorClass: "bg-[#475569] text-white",
  },
  missing_musicbrainz: {
    icon: SparkleIcon,
    tintClass: "bg-[#CBD5E1]/15 border-[#CBD5E1]/30",
    gradientClass:
      "from-[#64748B]/25 to-[#CBD5E1]/15 border-[#CBD5E1]/30 shadow-[0_0_20px_2px_rgba(203,213,225,0.35)]",
    iconColorClass: "text-[#CBD5E1]",
    badgeColorClass: "bg-[#64748B] text-white",
  },
  daypart: {
    icon: SunHorizonIcon,
    tintClass: "bg-[#4F5BD5]/15 border-[#4F5BD5]/30",
    gradientClass:
      "from-[#3A45B0]/25 to-[#626FE8]/15 border-[#626FE8]/30 shadow-[0_0_20px_2px_rgba(98,111,232,0.35)]",
    iconColorClass: "text-[#4F5BD5]",
    badgeColorClass: "bg-[#4F5BD5] text-white",
  },
  language: {
    icon: TranslateIcon,
    tintClass: "bg-[#14B8A6]/15 border-[#14B8A6]/30",
    gradientClass:
      "from-[#0D9488]/25 to-[#14B8A6]/15 border-[#14B8A6]/30 shadow-[0_0_20px_2px_rgba(20,184,166,0.35)]",
    iconColorClass: "text-[#14B8A6]",
    badgeColorClass: "bg-[#0D9488] text-white",
  },
  country: {
    icon: GlobeHemisphereWestIcon,
    tintClass: "bg-[#F59E0B]/15 border-[#F59E0B]/30",
    gradientClass:
      "from-[#D97706]/25 to-[#F59E0B]/15 border-[#F59E0B]/30 shadow-[0_0_20px_2px_rgba(245,158,11,0.35)]",
    iconColorClass: "text-[#F59E0B]",
    badgeColorClass: "bg-[#B45309] text-white",
  },
};

export function getPlaylistCardTheme(kind: PlaylistCardThemeKind): PlaylistCardTheme {
  return THEMES[kind];
}

/**
 * Curated 4-stop palettes per playlist kind for `generateEllipseGradientSvg`.
 * Each kind offers multiple palettes so cards in the same category still have
 * varying gradients while keeping the category's signature hue family.
 */
const DYNAMIC_PALETTES: Record<PlaylistCardThemeKind, string[][]> = {
  queue: [
    ["#1E3A8A", "#2563EB", "#3B82F6", "#0EA5E9"],
    ["#1D4ED8", "#312E81", "#60A5FA", "#0284C7"],
  ],
  decade: [
    ["#0E7490", "#0891B2", "#22D3EE", "#6366F1"],
    ["#155E75", "#0284C7", "#38BDF8", "#2DD4BF"],
    ["#164E63", "#0D9488", "#06B6D4", "#818CF8"],
  ],
  genre: [
    ["#15803D", "#16A34A", "#4ADE80", "#0D9488"],
    ["#166534", "#059669", "#34D399", "#22C55E"],
    ["#14532D", "#10B981", "#84CC16", "#0F766E"],
  ],
  smart: [
    ["#6B21A8", "#7E22CE", "#A855F7", "#EC4899"],
    ["#581C87", "#9333EA", "#C084FC", "#6366F1"],
    ["#4C1D95", "#7C3AED", "#D946EF", "#3B82F6"],
  ],
  manual: [
    ["#5B21B6", "#7C3AED", "#A78BFA", "#EC4899"],
    ["#4338CA", "#6D28D9", "#8B5CF6", "#0EA5E9"],
    ["#6D28D9", "#BE185D", "#C084FC", "#F59E0B"],
    ["#0F766E", "#4F46E5", "#8B5CF6", "#06B6D4"],
  ],
  file: [
    ["#9D174D", "#DB2777", "#EC4899", "#F43F5E"],
    ["#831843", "#BE185D", "#F472B6", "#A855F7"],
  ],
  bpm: [
    ["#86198F", "#C026D3", "#E879F9", "#F43F5E"],
    ["#701A75", "#A21CAF", "#D946EF", "#8B5CF6"],
    ["#9D174D", "#C026D3", "#F472B6", "#FB7185"],
  ],
  artist_tag: [
    ["#3F6212", "#65A30D", "#84CC16", "#10B981"],
    ["#365314", "#4D7C0F", "#A3E635", "#0D9488"],
    ["#166534", "#65A30D", "#22C55E", "#14B8A6"],
  ],
  favourites: [
    ["#9F1239", "#E11D48", "#F43F5E", "#FB7185"],
    ["#881337", "#BE123C", "#F43F5E", "#EC4899"],
  ],
  recently_added: [
    ["#854D0E", "#CA8A04", "#EAB308", "#F97316"],
    ["#713F12", "#D97706", "#FACC15", "#EA580C"],
  ],
  most_played: [
    ["#9A3412", "#EA580C", "#F97316", "#F59E0B"],
    ["#7C2D12", "#DC2626", "#FB923C", "#EAB308"],
  ],
  history: [
    ["#1E40AF", "#2563EB", "#60A5FA", "#6366F1"],
    ["#1D4ED8", "#3B82F6", "#93C5FD", "#0EA5E9"],
  ],
  missing_metadata: [["#334155", "#475569", "#64748B", "#94A3B8"]],
  missing_musicbrainz: [["#475569", "#64748B", "#94A3B8", "#6366F1"]],
  daypart: [
    ["#312E81", "#3A45B0", "#4F5BD5", "#818CF8"],
    ["#1E1B4B", "#4338CA", "#6366F1", "#38BDF8"],
  ],
  language: [
    ["#115E59", "#0D9488", "#14B8A6", "#0284C7"],
    ["#134E4A", "#0F766E", "#2DD4BF", "#3B82F6"],
  ],
  country: [
    ["#92400E", "#B45309", "#D97706", "#F59E0B"],
    ["#78350F", "#D97706", "#FBBF24", "#EA580C"],
  ],
};

function hashSeed(seed: string): number {
  let h = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

/**
 * Returns a deterministic 4-color gradient palette for a playlist's dynamic cover,
 * varying across playlists of the same kind via `seed`.
 */
export function getPlaylistGradientColors(kind: PlaylistCardThemeKind, seed: string): string[] {
  const palettes = DYNAMIC_PALETTES[kind] ?? DYNAMIC_PALETTES.manual;
  const idx = hashSeed(seed || kind) % palettes.length;
  return palettes[idx];
}
