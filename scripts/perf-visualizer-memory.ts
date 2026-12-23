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
 *   --presets <dir>    the preset folder to play, copied into the profile
 *   --out <csv>        one row per reading
 *   --only <names>     comma-separated scenarios: long, changes, quick, resize, reopen
 *   --scale <factor>   shorten or lengthen every scenario (0.05 makes a trial run)
 */

import { appendFileSync, cpSync, mkdirSync, writeFileSync } from "node:fs";
import { freemem } from "node:os";
import path from "node:path";
import { assertVisible, snapshotAsync, type Snapshot } from "./measure-memory";
import { AppProfile, pinWindow, type DevtoolsDriver } from "./throwaway-profile";

const args = process.argv.slice(2);
function option(flag: string, fallback?: string): string {
  const i = args.indexOf(flag);
  const value = i === -1 ? fallback : args[i + 1];
  if (value === undefined) throw new Error(`${flag} is required`);
  return value;
}

const scale = Number(option("--scale", "1"));
const only = option("--only", "long,changes,quick,resize,reopen").split(",");
const out = option("--out");
const WINDOW = { width: 1296, height: 759 };
const TYPES = ["app", "browser", "renderer", "gpu-process", "utility"];

const sleep = (sec: number) => new Promise((r) => setTimeout(r, sec * 1000));
const minutes = (n: number) => n * 60 * scale;
const times = (n: number) => Math.max(2, Math.round(n * scale));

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

async function main() {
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
    cpSync(option("--addons"), path.join(profile.dataDir, "addons"), { recursive: true });
    cpSync(option("--presets"), path.join(profile.dataDir, "Visualizer Presets"), {
      recursive: true,
    });
    const music = path.join(profile.root, "music");
    mkdirSync(music);
    writeSignal(path.join(music, "signal.wav"), 180);
    writeFileSync(
      out,
      `seconds,scenario,event,preset,frames,failed,total_mb,${TYPES.map((t) => `${t}_mb`)},free_mb\n`,
    );
    // Play the signed bundle: a dev folder left in the environment would replace it (#1426).
    delete process.env.LUMINOUS_ADDON_DEV_DIR;
    process.env.LUMINOUS_ADDON_FAKE_STORE = "owned";

    await profile.launch({ window: WINDOW });
    await profile.scanLibrary([music]);
    await using driver = await profile.connectDriver();
    await driver.invoke("set_volume", { volume: 0 });
    await driver.invoke("set_repeat_mode", { mode: "track" });
    const [song] = await driver.invoke<{ id: number }[]>("get_songs", { limit: 1, offset: 0 });
    await driver.invoke("play_song", { songId: song.id });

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
