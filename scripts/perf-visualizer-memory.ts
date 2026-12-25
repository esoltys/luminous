#!/usr/bin/env bun
/**
 * Measures the shader visualizer's memory over a long session (#3119), on a throwaway
 * profile with a release-optimized build. See docs/performance/README.md.
 *
 * Usage (Windows, with Luminous closed and the window left visible):
 *   bun run scripts/perf-visualizer-memory.ts --exe <exe> --addons <dir> --presets <dir> --out <csv>
 *
 * Options:
 *   --exe <path>       an optimized build with debug assertions on, which stands in for the Store
 *   --addons <dir>     the `addons` folder of an install that owns the visualizer engine
 *   --dev-addons <dir> unpacked add-on root (sets LUMINOUS_ADDON_DEV_DIR instead of --addons)
 *   --presets <dir>    optional preset folder to play, copied into the profile
 *   --out <csv>        one row per reading
 *   --only <names>     comma-separated scenarios: long, changes, quick, themes, resize, reopen
 *   --scale <factor>   shorten or lengthen every scenario (0.05 makes a trial run)
 */

import { appendFileSync, cpSync, mkdirSync, writeFileSync } from "node:fs";
import { freemem } from "node:os";
import path from "node:path";
import { deflateSync } from "node:zlib";
import { assertVisible, snapshotAsync, type Snapshot } from "./measure-memory";
import { AppProfile, pinWindow, type DevtoolsDriver } from "./throwaway-profile";

const args = process.argv.slice(2);
function optional(flag: string): string | undefined {
  const i = args.indexOf(flag);
  return i === -1 ? undefined : args[i + 1];
}
function option(flag: string, fallback?: string): string {
  const value = optional(flag) ?? fallback;
  if (value === undefined) throw new Error(`${flag} is required`);
  return value;
}

const scale = Number(option("--scale", "1"));
const only = option("--only", "long,changes,quick,themes,resize,reopen").split(",");
const out = option("--out");
const WINDOW = { width: 1296, height: 759 };
const TYPES = ["app", "browser", "renderer", "gpu-process", "utility"];
/** Contrasting dark and light album covers so Dynamic Artwork flips polarity across tracks. */
const THEME_ALBUMS: readonly { name: string; rgb: readonly [number, number, number] }[] = [
  { name: "crimson", rgb: [132, 22, 46] },
  { name: "ivory", rgb: [240, 232, 214] },
  { name: "teal", rgb: [14, 82, 96] },
  { name: "sky", rgb: [212, 228, 246] },
];

const sleep = (sec: number) => new Promise((r) => setTimeout(r, sec * 1000));
const minutes = (n: number) => n * 60 * scale;
const times = (n: number) => Math.max(2, Math.round(n * scale));

/** Minimal CRC32 for uncompressed PNG chunks. */
function crc32(buf: Buffer): number {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([len, body, crc]);
}

/** Writes a tiny 32x32 solid-color RGB PNG so Dynamic Artwork has real album art to extract. */
function writeSolidPng(file: string, rgb: readonly [number, number, number]): void {
  const size = 32;
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // 8-bit depth
  ihdr[9] = 2; // RGB
  const raw = Buffer.alloc((1 + size * 3) * size);
  for (let y = 0; y < size; y++) {
    const row = y * (1 + size * 3);
    raw[row] = 0; // filter: None
    for (let x = 0; x < size; x++) {
      raw[row + 1 + x * 3] = rgb[0];
      raw[row + 2 + x * 3] = rgb[1];
      raw[row + 3 + x * 3] = rgb[2];
    }
  }
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  writeFileSync(
    file,
    Buffer.concat([
      sig,
      pngChunk("IHDR", ihdr),
      pngChunk("IDAT", deflateSync(raw)),
      pngChunk("IEND", Buffer.alloc(0)),
    ]),
  );
}

/** A stereo sweep with a beat, so presets that react to bands and bass have something to draw. */
function writeSignal(file: string, seconds: number): void {
  const rate = 44_100;
  const frames = rate * seconds;
  const data = Buffer.alloc(44 + frames * 4);
  data.write("RIFF", 0);
  data.writeUInt32LE(36 + frames * 4, 4);
  data.write("WAVEfmt ", 8);
  data.writeUInt32LE(16, 16);
  data.writeUInt16LE(1, 20);
  data.writeUInt16LE(2, 22);
  data.writeUInt32LE(rate, 24);
  data.writeUInt32LE(rate * 4, 28);
  data.writeUInt16LE(4, 32);
  data.writeUInt16LE(16, 34);
  data.write("data", 36);
  data.writeUInt32LE(frames * 4, 40);
  let noise = 1;
  for (let i = 0; i < frames; i++) {
    const t = i / rate;
    const beat = Math.exp(-8 * (t % 0.5));
    noise = (noise * 48_271) % 2_147_483_647;
    const hiss = (noise / 2_147_483_647 - 0.5) * 0.15;
    const sweep = Math.sin(2 * Math.PI * (200 * t + 1500 * Math.sin(t / 7) ** 2));
    const bass = Math.sin(2 * Math.PI * 55 * t) * beat;
    const sample = (v: number) => Math.round(Math.max(-1, Math.min(1, v)) * 30_000);
    data.writeInt16LE(sample(0.5 * bass + 0.3 * sweep + hiss), 44 + i * 4);
    data.writeInt16LE(sample(0.5 * bass + 0.3 * sweep * Math.cos(t) - hiss), 46 + i * 4);
  }
  writeFileSync(file, data);
}

interface Page {
  preset: string | null;
  frames: number;
  failed: number;
}

/** What the page shows: the preset's name, live sandboxed frames and presets marked as failed. */
function readPage(driver: DevtoolsDriver): Promise<Page> {
  return driver.evaluate<Page>(`(() => {
    const view = document.querySelector('[data-testid="immersive-visualizer"]');
    const name = view?.querySelector('button span[title]');
    return {
      preset: name?.getAttribute('title') ?? null,
      frames: document.querySelectorAll('iframe[data-shader-frame]').length,
      failed: JSON.parse(localStorage.getItem('shader_preset_failures') ?? '[]').length,
    };
  })()`);
}

const click = (driver: DevtoolsDriver, testId: string) =>
  driver.evaluate(`document.querySelector('[data-testid="${testId}"]').click()`);
/** Clicking the stage moves to the next preset. */
const nextPreset = (driver: DevtoolsDriver) => click(driver, "immersive-visualizer-canvas");
const readBgMain = (driver: DevtoolsDriver) =>
  driver.evaluate<string>(
    `getComputedStyle(document.documentElement).getPropertyValue('--bg-main').trim()`,
  );

/**
 * Picks one of the dynamic themes (`"Luminous"` or `"System"`) through Settings → UI themes
 * and immediately returns to the visualizer (well inside the 5s frame-release timeout).
 */
async function selectDynamicTheme(
  driver: DevtoolsDriver,
  label: "Luminous" | "System",
): Promise<void> {
  await click(driver, "player-bar-visualizer-btn");
  await sleep(0.2);
  await driver.evaluate(`(() => {
    const settings = document.querySelector('button[data-walkthrough-target="library-folders"]');
    if (!settings) throw new Error('Settings sidebar button not found');
    settings.click();
  })()`);
  await sleep(0.2);
  await driver.evaluate(`(() => {
    const tab = [...document.querySelectorAll('[role="tab"]')].find((el) =>
      /themes/i.test(el.textContent ?? ''),
    );
    if (!tab) throw new Error('UI themes tab not found');
    tab.click();
  })()`);
  await sleep(0.2);
  await driver.evaluate(`(() => {
    const btn = document.querySelector('button[aria-pressed][aria-label="${label}"]');
    if (!btn) throw new Error('Theme button "${label}" not found');
    btn.click();
  })()`);
  await sleep(0.2);
  await click(driver, "player-bar-visualizer-btn");
  await sleep(1);
}

async function main() {
  const addonsDir = optional("--addons");
  const devAddonsDir = optional("--dev-addons");
  if (!addonsDir && !devAddonsDir) {
    throw new Error("Either --addons or --dev-addons is required");
  }
  if (addonsDir && devAddonsDir) {
    throw new Error("Pass either --addons or --dev-addons, not both");
  }
  const presetsDir = optional("--presets");

  const profile = new AppProfile({
    exe: option("--exe"),
    appState: {
      visualizer_preset: "shader-presets",
      layout_immersiveView: "cover",
      layout_immersiveMode: "false",
    },
  });
  const started = Date.now();
  try {
    if (addonsDir) {
      cpSync(addonsDir, path.join(profile.dataDir, "addons"), { recursive: true });
      // Play the signed bundle: a dev folder left in the environment would replace it (#1426).
      delete process.env.LUMINOUS_ADDON_DEV_DIR;
    } else if (devAddonsDir) {
      process.env.LUMINOUS_ADDON_DEV_DIR = path.resolve(devAddonsDir);
    }
    if (presetsDir) {
      cpSync(presetsDir, path.join(profile.dataDir, "Visualizer Presets"), {
        recursive: true,
      });
    }
    const music = path.join(profile.root, "music");
    mkdirSync(music);
    for (let i = 0; i < THEME_ALBUMS.length; i++) {
      const album = THEME_ALBUMS[i];
      const dir = path.join(music, album.name);
      mkdirSync(dir);
      writeSignal(path.join(dir, `${album.name}.wav`), i === 0 ? 180 : 30);
      writeSolidPng(path.join(dir, "cover.png"), album.rgb);
    }
    writeFileSync(
      out,
      `seconds,scenario,event,preset,frames,failed,total_mb,${TYPES.map((t) => `${t}_mb`)},free_mb\n`,
    );
    process.env.LUMINOUS_ADDON_FAKE_STORE = "owned";
    process.env.LUMINOUS_REMOTE_DEVTOOLS ??= "true";

    await profile.launch({ window: WINDOW });
    await profile.scanLibrary([music]);
    await using driver = await profile.connectDriver();
    await driver.invoke("set_volume", { volume: 0 });
    await driver.invoke("set_repeat_mode", { mode: "track" });
    const songs = await driver.invoke<{ id: number }[]>("get_songs", { limit: 10, offset: 0 });
    if (songs.length < THEME_ALBUMS.length) {
      throw new Error(`Expected ${THEME_ALBUMS.length} scanned songs, found ${songs.length}`);
    }
    await driver.invoke("play_song", { songId: songs[0].id });

    let scenario = "baseline";
    const read = async (event = "") => {
      const memory: Snapshot = await snapshotAsync();
      assertVisible(memory, false);
      const page = await readPage(driver);
      const row = [
        Math.round((Date.now() - started) / 1000),
        scenario,
        event,
        `"${(page.preset ?? "").replaceAll('"', '""')}"`,
        page.frames,
        page.failed,
        memory.privateBytesMb.toFixed(0),
        ...TYPES.map((t) => (memory.privateMbByType[t] ?? 0).toFixed(0)),
        (freemem() / 1024 / 1024).toFixed(0),
      ];
      appendFileSync(out, `${row.join(",")}\n`);
    };
    /** Reads every `every` seconds for `seconds`. */
    const watch = async (seconds: number, every: number, event = "") => {
      const end = Date.now() + seconds * 1000;
      do {
        await read(event);
        await sleep(every);
      } while (Date.now() < end);
    };
    /** Shows the visualizer view, from the player bar as a user would. */
    const show = async () => {
      await click(driver, "player-bar-visualizer-btn");
      await sleep(5);
    };

    await watch(minutes(2), 10);
    await show();

    if (only.includes("long")) {
      scenario = "long";
      await watch(minutes(60), 30);
    }
    if (only.includes("changes")) {
      scenario = "changes";
      for (let i = 0; i < times(20); i++) {
        await nextPreset(driver);
        await watch(180 * Math.min(1, scale * 5), 30, `preset ${i + 1}`);
      }
    }
    if (only.includes("quick")) {
      scenario = "quick";
      for (let round = 1; round <= 3; round++) {
        let reading = true;
        const clicking = (async () => {
          while (reading) {
            await nextPreset(driver);
            await sleep(0.25);
          }
        })();
        await watch(minutes(1), 0, `clicking ${round}`);
        reading = false;
        await clicking;
        await watch(minutes(3), 5, `settling ${round}`);
      }
    }
    if (only.includes("themes")) {
      // Rapid dark/light polarity flips on System, followed by Dynamic Artwork track switches
      // across contrasting album covers (60 transitions at scale=1) to verify shader theme
      // crossfades settle without leaking GPU or renderer memory (#3258).
      scenario = "themes-scheme";
      const schemeColors = new Set<string>();
      const schemeSwitches = times(30);
      try {
        for (let i = 1; i <= schemeSwitches; i++) {
          const mode = i % 2 === 1 ? "light" : "dark";
          await driver.send("Emulation.setEmulatedMedia", {
            features: [{ name: "prefers-color-scheme", value: mode }],
          });
          await sleep(0.35);
          schemeColors.add(await readBgMain(driver));
          if (i === 1 || i % 5 === 0 || i === schemeSwitches) {
            await read(`scheme ${i}/${schemeSwitches} (${mode})`);
          }
        }
      } finally {
        await driver.send("Emulation.setEmulatedMedia", { features: [] });
      }
      if (schemeColors.size < 2) {
        throw new Error(
          `Expected System dark/light transitions to change --bg-main, saw: ${[...schemeColors].join(", ")}`,
        );
      }

      scenario = "themes-artwork";
      await selectDynamicTheme(driver, "Luminous");
      const artworkColors = new Set<string>();
      const trackSwitches = times(30);
      try {
        for (let i = 1; i <= trackSwitches; i++) {
          const target = songs[i % songs.length];
          await driver.invoke("play_song", { songId: target.id });
          await sleep(0.6);
          artworkColors.add(await readBgMain(driver));
          if (i === 1 || i % 5 === 0 || i === trackSwitches) {
            await read(`artwork ${i}/${trackSwitches}`);
          }
        }
      } finally {
        await selectDynamicTheme(driver, "System");
      }
      if (artworkColors.size < 2) {
        throw new Error(
          `Expected Dynamic Artwork track transitions to change --bg-main, saw: ${[...artworkColors].join(", ")}`,
        );
      }

      scenario = "themes";
      await watch(minutes(3), 10, "settling");
    }
    if (only.includes("resize")) {
      scenario = "resize";
      for (let round = 1; round <= 10; round++) {
        for (let i = 0; i < times(20); i++) {
          pinWindow(WINDOW.width - (i % 5) * 80, WINDOW.height - (i % 4) * 40);
          await sleep(0.5);
        }
        for (let i = 0; i < times(3) * 2; i++) {
          await driver.evaluate(
            `window.dispatchEvent(new KeyboardEvent('keydown', { key: 'F11' }))`,
          );
          await sleep(2);
        }
        pinWindow(WINDOW.width, WINDOW.height);
        await sleep(10);
        await read(`round ${round}`);
      }
      await watch(minutes(3), 10, "settling");
    }
    if (only.includes("reopen")) {
      // Leaving the view releases the visualizer after a few seconds; showing the cover instead
      // disposes it at once. The wait below leaves both time to settle.
      for (const [name, leave] of [
        ["reopen-hide", "player-bar-visualizer-btn"],
        ["reopen-cover", "cover"],
      ] as const) {
        scenario = name;
        for (let i = 1; i <= times(20); i++) {
          if (leave === "cover") {
            await driver.evaluate(
              `document.querySelector('[data-testid="immersive-visualizer-header"] button').click()`,
            );
          } else {
            await click(driver, leave);
          }
          await sleep(15);
          await read(`closed ${i}`);
          await show();
          await sleep(3);
          await read(`open ${i}`);
        }
        await watch(minutes(3), 10, "settling");
      }
    }
  } finally {
    await profile.dispose();
  }
}

await main();
