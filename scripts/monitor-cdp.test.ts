import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CdpClient, parseArgs } from "./monitor-cdp";

/** What the fake renderer replies to a `Runtime.evaluate`; undefined means it never answers. */
let evaluate: (expression: string) => object | undefined;

class FakeWebSocket {
  static readonly OPEN = 1;
  readyState = FakeWebSocket.OPEN;
  onopen: (() => void) | null = null;
  onerror: ((e: unknown) => void) | null = null;
  onmessage: ((e: { data: string }) => void) | null = null;

  constructor() {
    queueMicrotask(() => this.onopen?.());
  }

  send(raw: string) {
    const { id, params } = JSON.parse(raw);
    const result = evaluate(params.expression);
    if (result) queueMicrotask(() => this.onmessage?.({ data: JSON.stringify({ id, result }) }));
  }

  close() {}
}

describe("CdpClient.eval", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("WebSocket", FakeWebSocket);
    vi.stubGlobal("fetch", async () =>
      Response.json([
        { type: "page", title: "Luminous", url: "", webSocketDebuggerUrl: "ws://127.0.0.1/page" },
      ]),
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  async function connected(evalTimeoutSec?: number) {
    const client = new CdpClient(evalTimeoutSec);
    await client.connect();
    return client;
  }

  it.each([
    { name: "the 15s default", timeoutSec: undefined, expectedSec: 15 },
    { name: "a configured timeout", timeoutSec: 3, expectedSec: 3 },
  ])("reports a timeout after $name when no answer comes", async ({ timeoutSec, expectedSec }) => {
    evaluate = () => undefined;
    const client = await connected(timeoutSec);

    let error: string | undefined;
    client.eval("new Promise(() => {})").then((res) => (error = res.error));

    await vi.advanceTimersByTimeAsync(expectedSec * 1000 - 1);
    expect(error).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(error).toBe(`Timed out after ${expectedSec}s waiting for Runtime.evaluate to finish`);
  });

  it("still answers later evaluations after one times out", async () => {
    evaluate = (expression) =>
      expression === "stuck" ? undefined : { result: { value: "Luminous" } };
    const client = await connected(3);

    const stuck = client.eval("stuck");
    await vi.advanceTimersByTimeAsync(3000);
    expect((await stuck).error).toContain("Timed out");
    expect(await client.eval("document.title")).toMatchObject({ value: "Luminous" });
  });

  it("returns the value and leaves no timer to keep the process alive", async () => {
    evaluate = () => ({ result: { value: 42 } });
    const client = await connected();

    const res = await client.eval("6 * 7");
    expect(res.value).toBe(42);
    expect(res.error).toBeUndefined();
    expect(vi.getTimerCount()).toBe(0);
  });

  it.each([
    {
      kind: "an Error",
      exception: { description: "Error: not settled" },
      error: "Error: not settled",
    },
    { kind: "a string", exception: { value: "not allowed" }, error: "not allowed" },
  ])("reports the reason of a promise rejected with $kind", async ({ exception, error }) => {
    evaluate = () => ({
      result: {},
      exceptionDetails: { text: "Uncaught (in promise)", exception },
    });
    const client = await connected();

    expect((await client.eval("x")).error).toBe(error);
  });
});

describe("parseArgs --timeout", () => {
  it("defaults to 15 seconds and accepts an override", () => {
    expect(parseArgs([]).timeoutSec).toBe(15);
    expect(parseArgs(["--eval", "1", "--timeout", "2.5"]).timeoutSec).toBe(2.5);
  });

  it.each([["abc"], ["0"], ["-1"], ["Infinity"], []])("rejects %s", (...value) => {
    expect(() => parseArgs(["--timeout", ...value])).toThrow("positive number of seconds");
  });
});
