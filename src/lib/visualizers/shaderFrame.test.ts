import { describe, it, expect, afterEach, vi } from "vitest";
import { LUMINOUS_DARK_COLORS, LUMINOUS_LIGHT_COLORS } from "../stores/theme.svelte";
import { toAddonPalette } from "../utils/addonBridge";
import { ShaderFrame } from "./shaderFrame";

const SIZE = { width: 4, height: 4 };
const DARK_THEME = toAddonPalette(LUMINOUS_DARK_COLORS);
const LIGHT_THEME = toAddonPalette(LUMINOUS_LIGHT_COLORS);

interface SentMessage {
  luminousAddon: number;
  kind: string;
  [key: string]: unknown;
}

/** The one hidden frame, with what the app posts to it captured. */
function page() {
  const element = document.querySelector<HTMLIFrameElement>("iframe[data-shader-frame]")!;
  const messages: SentMessage[] = [];
  const sent: string[] = [];
  element.contentWindow!.postMessage = ((message: SentMessage) => {
    messages.push(message);
    sent.push(message.kind);
  }) as Window["postMessage"];
  const answer = (data: object) =>
    window.dispatchEvent(
      new MessageEvent("message", {
        data: { luminousAddon: 1, ...data },
        source: element.contentWindow,
      }),
    );
  return { sent, messages, answer };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("ShaderFrame", () => {
  let frame: ShaderFrame;
  afterEach(() => {
    frame.dispose();
    vi.useRealTimers();
  });

  it("answers overlapping calls with their own replies", async () => {
    frame = new ShaderFrame("about:blank");
    const { sent, messages, answer } = page();
    answer({ kind: "ready" });
    await settle();

    const bitmap = {} as ImageBitmap;
    const picture = frame.render([], [], SIZE);
    const loaded = frame.load({ kind: "file", name: "a.milk", text: "text" }, SIZE);
    await settle();
    expect(sent).toEqual(["render"]);

    answer({ kind: "frame", bitmap });
    await settle();
    expect(sent).toEqual(["render", "load"]);
    expect(messages[1]).toMatchObject({ kind: "load", name: "a.milk", text: "text", ...SIZE });
    answer({ kind: "loaded" });

    expect(await picture).toBe(bitmap);
    expect(await loaded).toBeNull();
  });

  it("loads bundled presets via builtinId", async () => {
    frame = new ShaderFrame("about:blank");
    const { messages, answer } = page();
    answer({
      kind: "ready",
      builtins: [
        { id: "orbital-crescent", name: "Orbital Crescent" },
        { id: "bad:id", name: "Rejected Colon" },
        { id: "bad/id", name: "Rejected Slash" },
        { id: "orbital-crescent", name: "Duplicate" },
        { id: "prism", name: "Prism / Glass" },
      ],
    });
    await settle();

    expect(await frame.builtins()).toEqual([
      { id: "orbital-crescent", name: "Orbital Crescent" },
      { id: "prism", name: "Prism Glass" },
    ]);

    const loaded = frame.load({ kind: "builtin", id: "orbital-crescent" }, SIZE);
    await settle();
    expect(messages).toEqual([
      { luminousAddon: 1, kind: "load", builtinId: "orbital-crescent", ...SIZE },
    ]);
    answer({ kind: "loaded" });
    expect(await loaded).toBeNull();
  });

  it("returns an empty builtins list for older add-ons that omit builtins", async () => {
    frame = new ShaderFrame("about:blank");
    const { answer } = page();
    answer({ kind: "ready" });
    expect(await frame.builtins()).toEqual([]);
  });

  it("rejects builtins when the frame never starts", async () => {
    vi.useFakeTimers();
    frame = new ShaderFrame("about:blank");
    const pending = frame.builtins();
    const caught = pending.catch((err: unknown) => err);
    await vi.advanceTimersByTimeAsync(5000);
    expect(await caught).toBeInstanceOf(Error);
  });

  it("queues theme sent before ready and flushes it without blending before the first load", async () => {
    frame = new ShaderFrame("about:blank");
    const { messages, answer } = page();

    frame.setTheme(DARK_THEME, { blend: true });
    frame.setTheme(LIGHT_THEME, { blend: true });
    expect(messages).toEqual([]);

    const loaded = frame.load({ kind: "builtin", id: "lantern" }, SIZE);
    answer({ kind: "ready", builtins: [{ id: "lantern", name: "Lantern" }] });
    await settle();

    expect(messages).toEqual([
      { luminousAddon: 1, kind: "theme", theme: LIGHT_THEME, blend: false },
      { luminousAddon: 1, kind: "load", builtinId: "lantern", ...SIZE },
    ]);
    answer({ kind: "loaded" });
    expect(await loaded).toBeNull();
  });

  it("sends theme updates fire-and-forget without blocking or timing out on older add-ons", async () => {
    vi.useFakeTimers();
    frame = new ShaderFrame("about:blank");
    const { messages, answer } = page();
    answer({ kind: "ready" });
    await vi.advanceTimersByTimeAsync(0);

    // No reply is ever sent for theme messages; frame must not time out.
    frame.setTheme(DARK_THEME, { blend: true });
    await vi.advanceTimersByTimeAsync(10_000);

    const bitmap = {} as ImageBitmap;
    const picture = frame.render([], [], SIZE);
    await vi.advanceTimersByTimeAsync(0);
    answer({ kind: "frame", bitmap });
    expect(await picture).toBe(bitmap);
    expect(messages[0]).toEqual({
      luminousAddon: 1,
      kind: "theme",
      theme: DARK_THEME,
      blend: true,
    });
  });

  it("is hung for good once a reply times out, and closes a picture that comes late", async () => {
    vi.useFakeTimers();
    frame = new ShaderFrame("about:blank");
    const { sent, answer } = page();
    answer({ kind: "ready" });
    await vi.advanceTimersByTimeAsync(0);

    const picture = frame.render([], [], SIZE);
    const queued = frame.load({ kind: "file", name: "a.milk", text: "text" }, SIZE);
    await vi.advanceTimersByTimeAsync(5000);
    expect(await picture).toBeNull();
    expect(await queued).toBe("hung");
    expect(sent).toEqual(["render"]);

    const close = vi.fn();
    answer({ kind: "frame", bitmap: { close } as unknown as ImageBitmap });
    expect(close).toHaveBeenCalledOnce();
  });
});
