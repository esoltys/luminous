import { describe, it, expect, afterEach, vi } from "vitest";
import { ShaderFrame } from "./shaderFrame";

const SIZE = { width: 4, height: 4 };

/** The one hidden frame, with what the app posts to it captured. */
function page() {
  const element = document.querySelector<HTMLIFrameElement>("iframe[data-shader-frame]")!;
  const sent: string[] = [];
  element.contentWindow!.postMessage = ((message: { kind: string }) =>
    void sent.push(message.kind)) as Window["postMessage"];
  const answer = (data: object) =>
    window.dispatchEvent(
      new MessageEvent("message", {
        data: { luminousAddon: 1, ...data },
        source: element.contentWindow,
      }),
    );
  return { sent, answer };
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
    const { sent, answer } = page();
    answer({ kind: "ready" });
    await settle();

    const bitmap = {} as ImageBitmap;
    const picture = frame.render([], [], SIZE);
    const loaded = frame.load("a.milk", "text", SIZE);
    await settle();
    expect(sent).toEqual(["render"]);

    answer({ kind: "frame", bitmap });
    await settle();
    expect(sent).toEqual(["render", "load"]);
    answer({ kind: "loaded" });

    expect(await picture).toBe(bitmap);
    expect(await loaded).toBeNull();
  });

  it("is hung for good once a reply times out, and closes a picture that comes late", async () => {
    vi.useFakeTimers();
    frame = new ShaderFrame("about:blank");
    const { sent, answer } = page();
    answer({ kind: "ready" });
    await vi.advanceTimersByTimeAsync(0);

    const picture = frame.render([], [], SIZE);
    const queued = frame.load("a.milk", "text", SIZE);
    await vi.advanceTimersByTimeAsync(5000);
    expect(await picture).toBeNull();
    expect(await queued).toBe("hung");
    expect(sent).toEqual(["render"]);

    const close = vi.fn();
    answer({ kind: "frame", bitmap: { close } as unknown as ImageBitmap });
    expect(close).toHaveBeenCalledOnce();
  });
});
