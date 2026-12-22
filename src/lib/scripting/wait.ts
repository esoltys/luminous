import { tick } from "svelte";
import { listen } from "@tauri-apps/api/event";
import { themeStore } from "../stores/theme.svelte";
import { playerStore } from "../stores/player.svelte";
import type { ScriptWaitApi } from "./types";

/** How long one unloaded image may hold up `visualsSettled` before it is skipped. */
const IMAGE_LOAD_TIMEOUT_MS = 2000;

/**
 * Resolves once `img` is decoded, has failed, or hasn't loaded within the cap. Never rejects.
 * An image that hits the cap is skipped without decoding: `decode()` waits for the load, and
 * off-screen `loading="lazy"` artwork may never load. Decoding itself has no limit here.
 */
async function imageReady(img: HTMLImageElement): Promise<void> {
  if (!img.complete) {
    await new Promise<void>((resolve) => {
      const finish = () => {
        clearTimeout(timer);
        img.removeEventListener("load", finish);
        img.removeEventListener("error", finish);
        resolve();
      };
      const timer = setTimeout(finish, IMAGE_LOAD_TIMEOUT_MS);
      img.addEventListener("load", finish);
      img.addEventListener("error", finish);
    });
  }
  if (img.complete && img.naturalWidth > 0) await img.decode?.().catch(() => {});
}

/**
 * Settles as `work` does, or rejects with `timeoutMessage()` once `timeoutMs` has passed.
 * `work` isn't cancelled: whatever it leaves running must end by itself.
 */
async function withDeadline(
  work: () => Promise<void>,
  timeoutMs: number,
  timeoutMessage: () => string,
): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(timeoutMessage())), timeoutMs);
  });
  try {
    await Promise.race([work(), deadline]);
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Creates the event and state synchronization wait controller.
 */
export function createWaitController(): ScriptWaitApi {
  return {
    async forEvent<T = unknown>(
      eventName: string,
      predicate?: (payload: T) => boolean,
      timeoutMs = 10000,
    ): Promise<T> {
      return new Promise<T>((resolve, reject) => {
        let unlistenFn: (() => void) | null = null;
        let settled = false;

        const timer = setTimeout(() => {
          if (settled) return;
          settled = true;
          if (unlistenFn) unlistenFn();
          reject(new Error(`Timed out waiting for event "${eventName}" after ${timeoutMs}ms`));
        }, timeoutMs);

        listen<T>(eventName, (event) => {
          if (settled) return;
          try {
            if (!predicate || predicate(event.payload)) {
              settled = true;
              clearTimeout(timer);
              if (unlistenFn) unlistenFn();
              resolve(event.payload);
            }
          } catch (err) {
            settled = true;
            clearTimeout(timer);
            if (unlistenFn) unlistenFn();
            reject(err);
          }
        })
          .then((unlisten) => {
            if (settled) {
              unlisten();
            } else {
              unlistenFn = unlisten;
            }
          })
          .catch((err) => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            reject(err);
          });
      });
    },

    async forState(predicate: () => boolean, timeoutMs = 10000): Promise<void> {
      if (predicate()) return;

      const startTime = Date.now();
      return new Promise<void>((resolve, reject) => {
        const check = () => {
          try {
            if (predicate()) {
              resolve();
              return;
            }
          } catch (err) {
            reject(err);
            return;
          }

          if (Date.now() - startTime >= timeoutMs) {
            reject(new Error(`Timed out waiting for state condition after ${timeoutMs}ms`));
            return;
          }

          setTimeout(check, 25);
        };

        check();
      });
    },

    async settled(): Promise<void> {
      await tick();
      await new Promise<void>((resolve) => {
        if (typeof requestAnimationFrame === "function") {
          requestAnimationFrame(() => resolve());
        } else {
          setTimeout(resolve, 16);
        }
      });
      await tick();
    },

    async visualsSettled(timeoutMs = 10000): Promise<void> {
      let step = "";

      const settleAll = async () => {
        step = "a DOM render and animation frame";
        await this.settled();

        // The waits below get the full budget: their clocks start after the deadline's,
        // so the deadline always reports first and they then stop polling by themselves.
        if (themeStore.activeThemeId === "dynamic-artwork" && playerStore.currentSong) {
          step = "dynamic artwork colours";
          await this.forState(() => !themeStore.isExtractingArtworkColors, timeoutMs);
        }

        if (playerStore.currentSong) {
          step = "waveform or band data";
          await this.forState(
            () => document.querySelector('[data-waveform-loading="true"]') === null,
            timeoutMs,
          );
        }

        step = "artwork decoding";
        await Promise.all(Array.from(document.querySelectorAll("img"), imageReady));

        step = "the final paint";
        await this.settled();
      };

      // One deadline over every step: animation frames stop while the window is hidden or
      // minimized, and an image decode can stall, so no step is trusted to finish.
      await withDeadline(settleAll, timeoutMs, () => {
        const hint = document.hidden ? "; the window is hidden, so it paints no frames" : "";
        return `Timed out waiting for visuals to settle after ${timeoutMs}ms (stuck on ${step}${hint})`;
      });
    },
  };
}
