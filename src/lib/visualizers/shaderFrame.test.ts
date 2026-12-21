import { describe, it, expect, afterEach } from "vitest";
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
  afterEach(() => frame.dispose());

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
});
