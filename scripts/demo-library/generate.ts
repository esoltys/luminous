#!/usr/bin/env bun
/**
 * Generates the demo music library used for the user guide's screenshots (#3231).
 *
 *   bun scripts/demo-library/generate.ts <output folder>
 *
 * Everything is made here, from scratch: the music is synthesized by this script (no samples,
 * no recordings), the cover art is drawn by ImageMagick, and the artists, albums and songs are
 * invented. The output is dedicated to the public domain under CC0 1.0 (see README.md), so
 * screenshots of it are safe to publish. Needs ffmpeg and ImageMagick (`magick`) on PATH.
 * Output is deterministic: the same script makes the same library.
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync, existsSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

type Style = "folk" | "synth" | "ambient" | "rock" | "jazz" | "choral" | "chip";
type Codec = "flac" | "mp3" | "ogg" | "opus" | "flac24";

interface Track {
  title: string;
  bpm: number;
  /** Root note as a MIDI number. */
  root: number;
  minor: boolean;
  /** Length in seconds. */
  secs: number;
  /** Write the BPM into the file's tags, so detection has both kinds of song to show. */
  tagBpm?: boolean;
  /** Re-encode through lossy MP3 and back, so Audio health has something to flag. */
  fakeLossless?: boolean;
  rating?: number;
}

interface Album {
  artist: string;
  album: string;
  year: number;
  /** Set on a reissue, to show Original year. */
  originalYear?: number;
  genre: string;
  style: Style;
  codec: Codec;
  /** Cover art hue (0–360) and a second hue for the gradient. */
  hue: [number, number];
  /** Master level in dB, so the albums differ in loudness and ReplayGain has work to do. */
  level: number;
  compilation?: boolean;
  replayGain?: boolean;
  tracks: Track[];
}

const t = (
  title: string,
  bpm: number,
  root: number,
  minor: boolean,
  secs: number,
  extra: Partial<Track> = {},
): Track => ({
  title,
  bpm,
  root,
  minor,
  secs,
  ...extra,
});

export const ALBUMS: Album[] = [
  {
    artist: "Kestrel & Moss",
    album: "Salt Meadow",
    year: 2019,
    genre: "Folk",
    style: "folk",
    codec: "flac",
    hue: [28, 160],
    level: -17,
    replayGain: true,
    tracks: [
      t("Low Tide Morning", 96, 57, true, 214, { tagBpm: true }),
      t("The Salt Road", 104, 52, true, 187),
      t("Lantern Moth", 88, 59, false, 232),
      t("Kettle Song", 118, 57, false, 165, { tagBpm: true }),
      t("Driftwood Hymn", 72, 55, true, 251),
      t("Where the Reeds Bend", 100, 50, true, 203),
      t("Seven Gulls", 124, 62, false, 158),
      t("Hearth Light", 80, 53, false, 274),
    ],
  },
  {
    artist: "Nova Orrery",
    album: "Glass Cartography",
    year: 2023,
    genre: "Electronic",
    style: "synth",
    codec: "flac",
    hue: [265, 190],
    level: -13,
    tracks: [
      t("Meridian Lines", 122, 45, true, 236, { tagBpm: true }),
      t("Astrolabe", 126, 47, true, 258),
      t("Parallax Drive", 128, 43, true, 221),
      t("Cold Equinox", 118, 50, true, 244),
      t("Signal Garden", 124, 48, false, 207),
      t("Longitude", 120, 45, true, 281),
      t("Orrery Waltz", 114, 52, false, 196),
      t("Vanishing Point", 130, 46, true, 232),
      t("Last Light Over Glass", 110, 41, true, 305),
    ],
  },
  {
    artist: "Nova Orrery",
    album: "Slow Light",
    year: 2021,
    genre: "Ambient",
    style: "ambient",
    codec: "opus",
    hue: [205, 240],
    level: -20,
    tracks: [
      t("Afterglow", 60, 48, false, 312),
      t("Weightless Hours", 64, 53, true, 288),
      t("Tidal Memory", 58, 46, false, 341),
      t("Sleep Cartography", 62, 50, true, 365),
    ],
  },
  {
    artist: "The Lantern Vale",
    album: "Lowlands",
    year: 2018,
    originalYear: 2008,
    genre: "Indie Rock",
    style: "rock",
    codec: "mp3",
    hue: [8, 40],
    level: -11,
    tracks: [
      t("Wire and Wheat", 138, 52, false, 192, { tagBpm: true }),
      t("Paper Lanterns", 126, 57, false, 214),
      t("Eleven Windows", 144, 59, true, 176),
      t("Foxglove Parade", 132, 55, false, 201),
      t("Slow Burn Valley", 96, 50, true, 248),
      t("Midnight Hay", 150, 62, false, 163),
      t("Fences", 120, 54, true, 226),
      t("Your Name in Chalk", 108, 57, false, 239),
      t("Lowlands", 84, 52, true, 288),
    ],
  },
  {
    artist: "Amber Static",
    album: "Night Shift",
    year: 2016,
    genre: "Jazz",
    style: "jazz",
    codec: "flac24",
    hue: [42, 15],
    level: -18,
    replayGain: true,
    tracks: [
      t("Closing Time Blues", 76, 53, true, 262),
      t("Neon Rain", 108, 50, true, 221),
      t("Second Coffee", 132, 55, false, 187),
      t("Taxi for Two", 148, 58, false, 174),
      t("The Quiet Floor", 66, 48, true, 296),
      t("Last Train Home", 92, 52, true, 243),
      t("After the Encore", 120, 57, false, 205),
    ],
  },
  {
    artist: "Tidewater Hymnal",
    album: "Songs for a Small Boat",
    year: 2012,
    genre: "Choral",
    style: "choral",
    codec: "ogg",
    hue: [190, 215],
    level: -19,
    tracks: [
      t("Hail the Morning Tide", 84, 55, false, 168),
      t("Rope and Rail", 100, 57, false, 154),
      t("Fog Bell", 68, 52, true, 211),
      t("The Harbour Sleeps", 60, 50, true, 257),
      t("Haul Away Home", 112, 59, false, 149),
      t("Lighthouse Keeper", 76, 53, true, 226),
    ],
  },
  {
    artist: "Juniper Circuit",
    album: "Tiny Machines",
    year: 2025,
    genre: "Chiptune",
    style: "chip",
    codec: "flac",
    hue: [135, 95],
    level: -12,
    tracks: [
      t("Boot Sequence", 140, 48, false, 143, { tagBpm: true }),
      t("Pocket Dungeon", 152, 52, true, 168),
      t("Cartridge Dreams", 128, 55, false, 191),
      t("Pixel Rain", 136, 50, true, 177),
      t("Low Battery", 98, 47, true, 204),
      t("Save Point", 116, 53, false, 156),
      t("Game Over, Again", 160, 57, true, 132, { fakeLossless: true }),
    ],
  },
  {
    artist: "Various Artists",
    album: "Rainy Day Radio",
    year: 2022,
    genre: "Pop",
    style: "folk",
    codec: "mp3",
    hue: [215, 280],
    level: -15,
    compilation: true,
    tracks: [
      t("Umbrella Weather", 112, 55, false, 188),
      t("Window Seat", 90, 50, true, 205),
      t("Puddle Jumping", 134, 57, false, 164),
      t("Grey Skies, Warm Coffee", 78, 52, false, 233),
    ],
  },
];

const SR = 44100;

// A small seeded generator, so a given track always comes out the same.
function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let x = s;
    x = Math.imul(x ^ (x >>> 15), x | 1);
    x ^= x + Math.imul(x ^ (x >>> 7), x | 61);
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
}

const hz = (midi: number) => 440 * Math.pow(2, (midi - 69) / 12);
const MAJOR = [0, 2, 4, 5, 7, 9, 11];
const MINOR = [0, 2, 3, 5, 7, 8, 10];
const PROGRESSIONS = [
  [0, 5, 3, 4],
  [0, 3, 4, 3],
  [0, 4, 5, 3],
  [0, 2, 3, 4],
];

type Wave = "sine" | "saw" | "square" | "tri";
function osc(kind: Wave, phase: number): number {
  const p = phase - Math.floor(phase);
  switch (kind) {
    case "sine":
      return Math.sin(2 * Math.PI * p);
    case "saw":
      return 2 * p - 1;
    case "square":
      return p < 0.5 ? 1 : -1;
    default:
      return 4 * Math.abs(p - 0.5) - 1;
  }
}

/** Mixes one note into the stereo buffers: a decaying (or sustained) tone at `pan` (-1..1). */
function note(
  L: Float32Array,
  R: Float32Array,
  start: number,
  dur: number,
  freq: number,
  amp: number,
  kind: Wave,
  pan: number,
  attack = 0.01,
  release = 0.15,
  decay = 0,
) {
  const n = Math.floor((dur + release) * SR);
  const gl = amp * Math.cos(((pan + 1) * Math.PI) / 4);
  const gr = amp * Math.sin(((pan + 1) * Math.PI) / 4);
  const s0 = Math.floor(start * SR);
  for (let i = 0; i < n; i++) {
    const idx = s0 + i;
    if (idx >= L.length) break;
    const time = i / SR;
    let env = time < attack ? time / attack : 1;
    if (decay > 0) env *= Math.exp(-time * decay);
    if (time > dur) env *= Math.max(0, 1 - (time - dur) / release);
    const v = osc(kind, freq * time) * env;
    L[idx] += v * gl;
    R[idx] += v * gr;
  }
}

function drum(
  L: Float32Array,
  R: Float32Array,
  start: number,
  kind: "kick" | "snare" | "hat",
  amp: number,
  rand: () => number,
) {
  const dur = kind === "kick" ? 0.22 : kind === "snare" ? 0.18 : 0.05;
  const n = Math.floor(dur * SR);
  const s0 = Math.floor(start * SR);
  let lp = 0;
  for (let i = 0; i < n; i++) {
    const idx = s0 + i;
    if (idx >= L.length) break;
    const time = i / SR;
    let v: number;
    if (kind === "kick") {
      const f = 45 + 110 * Math.exp(-time * 28);
      v = Math.sin(2 * Math.PI * f * time) * Math.exp(-time * 14);
    } else if (kind === "snare") {
      v =
        (rand() * 2 - 1) * Math.exp(-time * 22) * 0.8 +
        Math.sin(2 * Math.PI * 190 * time) * Math.exp(-time * 30) * 0.4;
    } else {
      const noise = rand() * 2 - 1;
      lp = noise - lp * 0.6; // crude high-pass
      v = lp * Math.exp(-time * 90) * 0.5;
    }
    L[idx] += v * amp;
    R[idx] += v * amp;
  }
}

/** Renders one song to stereo float buffers. */
function render(album: Album, track: Track, seed: number): [Float32Array, Float32Array] {
  const rand = rng(seed);
  const total = Math.floor(track.secs * SR);
  const L = new Float32Array(total);
  const R = new Float32Array(total);
  const beat = 60 / track.bpm;
  const bar = beat * 4;
  const scale = track.minor ? MINOR : MAJOR;
  const prog = PROGRESSIONS[seed % PROGRESSIONS.length];
  const degree = (d: number, oct = 0) => track.root + scale[d % 7] + 12 * (Math.floor(d / 7) + oct);
  const bars = Math.floor(track.secs / bar);
  const style = album.style;
  // Sections: the song builds from sparse to full and thins out at the end.
  const density = (b: number) => {
    const x = b / bars;
    if (x < 0.1) return 0.35;
    if (x < 0.3) return 0.65;
    if (x > 0.92) return 0.3;
    return 1;
  };

  for (let b = 0; b < bars; b++) {
    const chordRoot = prog[b % 4];
    const chord = [0, 2, 4].map((o) => degree(chordRoot + o));
    const t0 = b * bar;
    const d = density(b);
    const padKind: Wave =
      style === "synth" ? "saw" : style === "chip" ? "square" : style === "choral" ? "sine" : "tri";
    const padAmp = style === "ambient" ? 0.12 : style === "choral" ? 0.1 : 0.05;
    // Pad: the chord held for the bar.
    for (const m of chord) {
      note(L, R, t0, bar, hz(m), padAmp * d, padKind, rand() * 0.8 - 0.4, 0.2, 0.4);
      if (style === "choral" || style === "ambient")
        note(
          L,
          R,
          t0,
          bar,
          hz(m + 12) * 1.003,
          padAmp * 0.6 * d,
          "sine",
          rand() * 0.8 - 0.4,
          0.4,
          0.5,
        );
    }
    if (style === "ambient") continue;
    // Bass on the chord root.
    const bassKind: Wave = style === "synth" || style === "chip" ? "saw" : "sine";
    const bassStep = style === "synth" ? beat / 2 : style === "jazz" ? beat : beat * 2;
    for (let s = 0; s < bar / bassStep; s++) {
      const m = style === "jazz" ? chord[s % 3] - 12 : chordRoot >= 0 ? degree(chordRoot, -2) : 36;
      note(
        L,
        R,
        t0 + s * bassStep,
        bassStep * 0.9,
        hz(m),
        0.18 * d,
        bassKind,
        0,
        0.005,
        0.05,
        style === "folk" ? 3 : 0,
      );
    }
    // Melody: an arpeggio through the chord, with a few chances taken.
    const stepLen = style === "folk" || style === "choral" ? beat / 2 : beat / 4;
    const leadKind: Wave = style === "chip" ? "square" : style === "synth" ? "saw" : "tri";
    const steps = Math.floor(bar / stepLen);
    for (let s = 0; s < steps; s++) {
      if (rand() < (style === "choral" ? 0.45 : 0.28) * (2 - d)) continue;
      const idx = (s * 3 + Math.floor(rand() * 2)) % 7;
      const m = degree(chordRoot + idx, 1);
      note(
        L,
        R,
        t0 + s * stepLen,
        stepLen * 0.85,
        hz(m),
        0.07 * d,
        leadKind,
        rand() * 0.6 - 0.3,
        0.004,
        0.08,
        style === "folk" ? 5 : 2,
      );
    }
    // Drums.
    if (style === "folk" || style === "choral") {
      if (d > 0.6)
        for (let s = 0; s < 8; s++) drum(L, R, t0 + s * (beat / 2), "hat", 0.06 * d, rand);
    } else {
      for (let q = 0; q < 4; q++) {
        const tq = t0 + q * beat;
        if (style !== "jazz" && d > 0.6) drum(L, R, tq, "kick", 0.5, rand);
        if (q % 2 === 1 && d > 0.6)
          drum(L, R, tq, style === "jazz" ? "hat" : "snare", style === "jazz" ? 0.1 : 0.32, rand);
        if (d > 0.35) {
          drum(L, R, tq, "hat", 0.07, rand);
          drum(L, R, tq + beat / 2, "hat", 0.05, rand);
        }
      }
    }
  }

  // Normalize to the album's level (RMS-ish), with a short fade in and out.
  let sum = 0;
  for (let i = 0; i < total; i += 7) sum += L[i] * L[i] + R[i] * R[i];
  const rms = Math.sqrt(sum / ((total / 7) * 2)) || 1;
  const gain = Math.pow(10, album.level / 20) / rms;
  const fade = Math.floor(0.8 * SR);
  for (let i = 0; i < total; i++) {
    let g = gain;
    if (i < fade) g *= i / fade;
    if (total - i < fade) g *= (total - i) / fade;
    L[i] = Math.max(-0.97, Math.min(0.97, Math.tanh(L[i] * g * 0.9)));
    R[i] = Math.max(-0.97, Math.min(0.97, Math.tanh(R[i] * g * 0.9)));
  }
  return [L, R];
}

function writeWav(file: string, L: Float32Array, R: Float32Array) {
  const n = L.length;
  const buf = Buffer.alloc(44 + n * 4);
  buf.write("RIFF", 0);
  buf.writeUInt32LE(36 + n * 4, 4);
  buf.write("WAVEfmt ", 8);
  buf.writeUInt32LE(16, 16);
  buf.writeUInt16LE(1, 20);
  buf.writeUInt16LE(2, 22);
  buf.writeUInt32LE(SR, 24);
  buf.writeUInt32LE(SR * 4, 28);
  buf.writeUInt16LE(4, 32);
  buf.writeUInt16LE(16, 34);
  buf.write("data", 36);
  buf.writeUInt32LE(n * 4, 40);
  for (let i = 0; i < n; i++) {
    buf.writeInt16LE(Math.round(L[i] * 32767), 44 + i * 4);
    buf.writeInt16LE(Math.round(R[i] * 32767), 46 + i * 4);
  }
  writeFileSync(file, buf);
}

function run(cmd: string, args: string[]) {
  const r = spawnSync(cmd, args, { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(" ")}\n${r.stderr}`);
}

const safe = (s: string) => s.replace(/[\\/:*?"<>|]/g, "_");

/** A soft abstract cover: two hues in a diagonal gradient with a few translucent circles. */
function drawCover(file: string, hue: [number, number], seed: number) {
  const rand = rng(seed);
  const hsl = (h: number, s: number, l: number) => `hsl(${h},${s}%,${l}%)`;
  const args = ["-size", "600x600", `gradient:${hsl(hue[0], 55, 38)}-${hsl(hue[1], 60, 18)}`];
  for (let i = 0; i < 5; i++) {
    const cx = Math.floor(rand() * 600);
    const cy = Math.floor(rand() * 600);
    const r = 60 + Math.floor(rand() * 170);
    const h = rand() < 0.5 ? hue[0] : hue[1];
    args.push(
      "-fill",
      `hsla(${h},70%,${55 + Math.floor(rand() * 25)}%,0.28)`,
      "-draw",
      `circle ${cx},${cy} ${cx + r},${cy}`,
    );
  }
  args.push("-quality", "90", file);
  run("magick", args);
}

function main() {
  const out = process.argv[2];
  if (!out) {
    console.error("usage: bun scripts/demo-library/generate.ts <output folder>");
    process.exit(2);
  }
  const root = path.resolve(out);
  if (existsSync(root)) {
    console.error(`${root} already exists; choose a new folder.`);
    process.exit(2);
  }
  mkdirSync(root, { recursive: true });
  const work = mkdtempSync(path.join(tmpdir(), "luminous-demo-"));
  let seed = 1000;
  for (const album of ALBUMS) {
    seed += 17;
    const artistDir = path.join(root, safe(album.artist));
    const albumDir = path.join(artistDir, safe(album.album));
    mkdirSync(albumDir, { recursive: true });
    const cover = path.join(work, `${safe(album.album)}.jpg`);
    drawCover(cover, album.hue, seed);
    const embedsCover = album.codec !== "ogg" && album.codec !== "opus";
    if (!embedsCover)
      run("magick", [cover, "-resize", "600x600", path.join(albumDir, "cover.jpg")]);
    album.tracks.forEach((track, i) => {
      const n = i + 1;
      const [L, R] = render(album, track, seed + n * 31);
      const wav = path.join(work, "song.wav");
      writeWav(wav, L, R);
      let source = wav;
      if (track.fakeLossless) {
        const lossy = path.join(work, "lossy.mp3");
        run("ffmpeg", ["-y", "-loglevel", "error", "-i", wav, "-b:a", "128k", lossy]);
        source = path.join(work, "decoded.wav");
        run("ffmpeg", ["-y", "-loglevel", "error", "-i", lossy, source]);
      }
      const ext = { flac: "flac", flac24: "flac", mp3: "mp3", ogg: "ogg", opus: "opus" }[
        album.codec
      ];
      const file = path.join(albumDir, `${String(n).padStart(2, "0")} ${safe(track.title)}.${ext}`);
      const tags: string[] = [
        `title=${track.title}`,
        `artist=${album.artist}`,
        `album_artist=${album.artist}`,
        `album=${album.album}`,
        `track=${n}/${album.tracks.length}`,
        `date=${album.year}`,
        `genre=${album.genre}`,
      ];
      if (album.originalYear)
        tags.push(
          album.codec === "mp3"
            ? `TORY=${album.originalYear}`
            : `originalyear=${album.originalYear}`,
        );
      if (album.compilation) tags.push("compilation=1");
      if (track.tagBpm) tags.push(`${album.codec === "mp3" ? "TBPM" : "BPM"}=${track.bpm}`);
      const args = ["-y", "-loglevel", "error", "-i", source];
      if (embedsCover)
        args.push("-i", cover, "-map", "0:a", "-map", "1:v", "-disposition:v", "attached_pic");
      switch (album.codec) {
        case "flac":
          args.push("-c:a", "flac", "-c:v", "copy");
          break;
        case "flac24":
          args.push("-c:a", "flac", "-sample_fmt", "s32", "-ar", "96000", "-c:v", "copy");
          break;
        case "mp3":
          args.push("-c:a", "libmp3lame", "-q:a", "0", "-id3v2_version", "3", "-c:v", "copy");
          break;
        case "ogg":
          args.push("-c:a", "libvorbis", "-q:a", "6");
          break;
        case "opus":
          args.push("-c:a", "libopus", "-b:a", "160k");
          break;
      }
      for (const tag of tags) args.push("-metadata", tag);
      args.push(file);
      run("ffmpeg", args);
      console.log(`${path.relative(root, file)}`);
    });
  }
  writeFileSync(
    path.join(root, "LICENSE.txt"),
    "This demo library was generated by scripts/demo-library/generate.ts in the Luminous repository.\n" +
      "The music is synthesized by that script and the cover art is drawn by it; the artists, albums and songs are invented.\n" +
      "To the extent possible under law, the output is dedicated to the public domain under CC0 1.0 Universal:\n" +
      "https://creativecommons.org/publicdomain/zero/1.0/\n",
  );
  rmSync(work, { recursive: true, force: true });
  console.log(`\nDemo library written to ${root}`);
}

main();
