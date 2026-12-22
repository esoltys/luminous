#!/usr/bin/env bun
/**
 * Monitors a running Luminous remote devtools session (port 9222) via the Chrome
 * DevTools Protocol (CDP).
 *
 * Measures renderer event loop latency, evaluates expressions, tracks document
 * visibility, and can test window minimization / restoration responsiveness.
 *
 * Requires Luminous to be running in dev mode (`bun run tauri dev`).
 * (Dev builds automatically export remote devtools on port 9222 via LUMINOUS_REMOTE_DEVTOOLS=true).
 *
 * Usage:
 *   bun run scripts/monitor-cdp.ts                          # Single latency & state check
 *   bun run scripts/monitor-cdp.ts --watch                  # Continuous heartbeat monitoring
 *   bun run scripts/monitor-cdp.ts --watch --interval 3     # Poll every 3 seconds
 *   bun run scripts/monitor-cdp.ts --eval "document.title"  # Evaluate arbitrary JS in webview
 *   bun run scripts/monitor-cdp.ts --eval "<js>" --timeout 60 # Allow a slow expression 60s
 *   bun run scripts/monitor-cdp.ts --minimize --duration 10 # Minimize, monitor for 10s, and restore
 */

interface CdpTarget {
  id: string;
  title: string;
  type: string;
  url: string;
  webSocketDebuggerUrl?: string;
}

interface EvalResult {
  value: any;
  latencyMs: number;
  error?: string;
}

/** Above the 10s default of the in-app `wait.*` helpers, so their more specific error arrives first. */
const DEFAULT_EVAL_TIMEOUT_SEC = 15;

export class CdpClient {
  private ws: WebSocket | null = null;
  private nextId = 1;
  private pending = new Map<number, { resolve: (val: any) => void; reject: (err: any) => void }>();
  private targetId: string | null = null;

  /** @param evalTimeoutSec Longest any one `eval` may take before it reports a timeout. */
  constructor(private readonly evalTimeoutSec = DEFAULT_EVAL_TIMEOUT_SEC) {}

  async connect(port = 9222): Promise<string> {
    const jsonEndpoint = `http://127.0.0.1:${port}/json`;
    let wsUrl: string | undefined;
    let pageTitle = "Luminous";

    try {
      const res = await fetch(jsonEndpoint);
      if (res.ok) {
        const targets = (await res.json()) as CdpTarget[];
        const target =
          targets.find(
            (t) =>
              t.type === "page" &&
              (t.title.includes("Luminous") || t.url.includes("localhost:1420")),
          ) ?? targets.find((t) => t.type === "page");
        if (target && target.webSocketDebuggerUrl) {
          wsUrl = target.webSocketDebuggerUrl;
          pageTitle = target.title;
        }
      }
    } catch {
      // Fall through to try Linux WebKitGTK inspector endpoint
    }

    if (!wsUrl) {
      try {
        const rootRes = await fetch(`http://127.0.0.1:${port}/`);
        if (rootRes.ok) {
          const html = await rootRes.text();
          const wsMatch = html.match(/\/socket\/[^\s'"]+/);
          if (wsMatch) {
            wsUrl = `ws://127.0.0.1:${port}${wsMatch[0]}`;
            const titleMatch = html.match(/class="targetname">([^<]+)<\/div>/);
            if (titleMatch && titleMatch[1].trim()) {
              pageTitle = titleMatch[1].trim();
            }
          }
        }
      } catch {
        // Fall through to throw
      }
    }

    if (!wsUrl) {
      throw new Error(
        `Failed to connect to CDP endpoint at http://127.0.0.1:${port}.\n` +
          `Is Luminous running in dev mode?\n` +
          `  bun run tauri dev`,
      );
    }

    this.ws = new WebSocket(wsUrl);

    this.ws.onmessage = (event) => {
      try {
        const msg = JSON.parse(String(event.data));
        if (msg.method === "Target.targetCreated" && msg.params?.targetInfo?.targetId) {
          this.targetId = msg.params.targetInfo.targetId;
          return;
        }
        if (msg.method === "Target.dispatchMessageFromTarget" && msg.params?.message) {
          const innerMsg = JSON.parse(msg.params.message);
          if (innerMsg.id && this.pending.has(innerMsg.id)) {
            const handler = this.pending.get(innerMsg.id)!;
            this.pending.delete(innerMsg.id);
            if (innerMsg.error) {
              handler.reject(innerMsg.error);
            } else {
              handler.resolve(innerMsg.result);
            }
          }
          return;
        }
        if (msg.id && this.pending.has(msg.id)) {
          const handler = this.pending.get(msg.id)!;
          this.pending.delete(msg.id);
          if (msg.error) {
            handler.reject(msg.error);
          } else {
            handler.resolve(msg.result);
          }
        }
      } catch (err) {
        console.error("Failed to parse CDP message:", err);
      }
    };

    this.ws.onerror = (err) => {
      console.error("CDP WebSocket error:", err);
    };

    await new Promise<void>((resolve, reject) => {
      if (!this.ws) return reject(new Error("WebSocket not created"));
      const isWebKit = wsUrl.includes("/socket/");
      const timer = setTimeout(() => {
        if (!isWebKit || this.targetId) resolve();
        else reject(new Error("Timed out waiting for WebKit targetCreated"));
      }, 3000);

      const checkReady = () => {
        if (!isWebKit || this.targetId) {
          clearTimeout(timer);
          resolve();
        }
      };

      this.ws.onopen = () => checkReady();
      this.ws.onerror = (e) => {
        clearTimeout(timer);
        reject(e);
      };

      // Wrap onmessage to trigger checkReady when targetId arrives
      const origHandler = this.ws.onmessage;
      this.ws.onmessage = (ev) => {
        origHandler?.call(this.ws, ev);
        checkReady();
      };
    });

    return pageTitle;
  }

  /** Sends a raw CDP command. Without `timeoutSec` it waits for the reply indefinitely. */
  send(method: string, params: Record<string, any> = {}, timeoutSec?: number): Promise<any> {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(new Error("CDP WebSocket is not connected"));
    }
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      let timer: ReturnType<typeof setTimeout> | undefined;
      if (timeoutSec !== undefined) {
        timer = setTimeout(() => {
          this.pending.delete(id);
          reject(new Error(`Timed out after ${timeoutSec}s waiting for ${method} to finish`));
        }, timeoutSec * 1000);
      }
      this.pending.set(id, {
        resolve: (val) => {
          clearTimeout(timer);
          resolve(val);
        },
        reject: (err) => {
          clearTimeout(timer);
          reject(err);
        },
      });
      if (this.targetId) {
        this.ws!.send(
          JSON.stringify({
            id: this.nextId++,
            method: "Target.sendMessageToTarget",
            params: {
              targetId: this.targetId,
              message: JSON.stringify({ id, method, params }),
            },
          }),
        );
      } else {
        this.ws!.send(JSON.stringify({ id, method, params }));
      }
    });
  }

  /**
   * Evaluates `expression` in the page, awaiting a promise result. Never rejects: a thrown
   * error, a rejected promise or a timeout (a promise that never settles, or a blocked
   * renderer) comes back as `error`.
   */
  async eval(expression: string, awaitPromise = true): Promise<EvalResult> {
    const t0 = performance.now();
    try {
      const res = await this.send(
        "Runtime.evaluate",
        { expression, returnByValue: true, awaitPromise },
        this.evalTimeoutSec,
      );
      const latencyMs = Number((performance.now() - t0).toFixed(2));
      if (res?.exceptionDetails) {
        return {
          value: undefined,
          latencyMs,
          // For a rejected promise `text` is only "Uncaught (in promise)"; the message is here.
          error:
            res.exceptionDetails.exception?.description ||
            res.exceptionDetails.text ||
            "Evaluation exception",
        };
      }
      return {
        value: res?.result?.value,
        latencyMs,
      };
    } catch (e: any) {
      const latencyMs = Number((performance.now() - t0).toFixed(2));
      return {
        value: undefined,
        latencyMs,
        error: e.message || String(e),
      };
    }
  }

  close(): void {
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
  }
}

export function parseArgs(args: string[]) {
  const get = (flag: string) => {
    const i = args.indexOf(flag);
    return i !== -1 && i + 1 < args.length ? args[i + 1] : undefined;
  };

  const timeoutSec = args.includes("--timeout")
    ? Number(get("--timeout"))
    : DEFAULT_EVAL_TIMEOUT_SEC;
  if (!(timeoutSec > 0 && Number.isFinite(timeoutSec))) {
    throw new Error("--timeout needs a positive number of seconds");
  }

  return {
    timeoutSec,
    port: Number(get("--port") ?? "9222"),
    watch: args.includes("--watch"),
    intervalSec: Number(get("--interval") ?? "2"),
    durationSec: get("--duration") ? Number(get("--duration")) : undefined,
    evalExpr: get("--eval"),
    minimize: args.includes("--minimize"),
    unminimize: args.includes("--unminimize") || args.includes("--restore"),
    help: args.includes("--help") || args.includes("-h"),
  };
}

/** An evaluation's value for display, or its error in place of a misleading `undefined`. */
function show(res: EvalResult): string {
  return res.error ? `<${res.error}>` : String(res.value);
}

function printHelp() {
  console.log(`
Luminous CDP Monitor & Diagnostics

Usage:
  bun run scripts/monitor-cdp.ts [options]

Options:
  --port <port>       CDP debugging port (default: 9222)
  --watch             Continuously monitor latency, title, and visibility
  --interval <sec>    Interval between checks in seconds (default: 2)
  --duration <sec>    Total duration to run monitoring before exiting
  --eval <expr>       Evaluate an arbitrary JavaScript expression in the webview
  --timeout <sec>     Longest any one evaluation may take (default: ${DEFAULT_EVAL_TIMEOUT_SEC})
  --minimize          Minimize the window, monitor for duration (default 10s), then restore
  --unminimize        Restore / unminimize the window
  --help, -h          Show this help message
`);
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));

  if (opts.help) {
    printHelp();
    return;
  }

  const client = new CdpClient(opts.timeoutSec);
  const pageTitle = await client.connect(opts.port);
  console.log(`Connected to Luminous WebView (Target: "${pageTitle}")`);

  if (opts.evalExpr) {
    const res = await client.eval(opts.evalExpr);
    console.log(`Latency: ${res.latencyMs}ms`);
    if (res.error) {
      console.error(`Error: ${res.error}`);
      process.exitCode = 1;
    } else {
      console.log(`Result:`, res.value);
    }
    client.close();
    return;
  }

  if (opts.unminimize) {
    console.log("Restoring / unminimizing window...");
    const res = await client.eval(
      `window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('plugin:window|unminimize') : null`,
    );
    console.log(`Unminimize command executed in ${res.latencyMs}ms`);
    client.close();
    return;
  }

  if (opts.minimize) {
    const duration = opts.durationSec ?? 10;
    console.log(`Minimizing window and monitoring responsiveness for ${duration}s...`);
    const minRes = await client.eval(
      `window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('plugin:window|minimize') : null`,
    );
    console.log(`Minimize invocation latency: ${minRes.latencyMs}ms`);

    const startTime = Date.now();
    let tick = 0;
    while (Date.now() - startTime < duration * 1000) {
      await new Promise((r) => setTimeout(r, opts.intervalSec * 1000));
      tick++;
      const [titleRes, hiddenRes] = await Promise.all([
        client.eval("document.title"),
        client.eval("document.hidden"),
      ]);
      console.log(
        `  [+${tick * opts.intervalSec}s] Title: '${show(titleRes)}' | hidden: ${show(hiddenRes)} | Latency: ${titleRes.latencyMs}ms`,
      );
    }

    console.log("Restoring window...");
    const restoreRes = await client.eval(
      `window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('plugin:window|unminimize') : null`,
    );
    const postTitle = await client.eval("document.title");
    console.log(
      `Restored window in ${restoreRes.latencyMs}ms. Current title: '${show(postTitle)}' (heartbeat: ${postTitle.latencyMs}ms)`,
    );
    client.close();
    return;
  }

  if (opts.watch) {
    console.log(
      `Monitoring renderer responsiveness every ${opts.intervalSec}s (Ctrl+C to stop)...`,
    );
    const startTime = Date.now();
    while (true) {
      if (opts.durationSec && Date.now() - startTime >= opts.durationSec * 1000) {
        break;
      }
      const [titleRes, hiddenRes] = await Promise.all([
        client.eval("document.title"),
        client.eval("document.hidden"),
      ]);
      const timestamp = new Date().toLocaleTimeString();
      console.log(
        `[${timestamp}] Latency: ${titleRes.latencyMs.toFixed(1).padStart(5)}ms | Title: '${show(titleRes)}' | hidden: ${show(hiddenRes)}`,
      );
      await new Promise((r) => setTimeout(r, opts.intervalSec * 1000));
    }
    client.close();
    return;
  }

  // Single check
  const [titleRes, hiddenRes, readyRes] = await Promise.all([
    client.eval("document.title"),
    client.eval("document.hidden"),
    client.eval("document.readyState"),
  ]);

  console.log("\n--- Luminous Webview Status ---");
  console.log(`Document Title: '${show(titleRes)}'`);
  console.log(`Ready State:    ${show(readyRes)}`);
  console.log(`Hidden:         ${show(hiddenRes)}`);
  console.log(`CDP Latency:    ${titleRes.latencyMs}ms`);

  if (titleRes.latencyMs > 100) {
    console.warn(
      `\nWARNING: High latency (${titleRes.latencyMs}ms). The renderer event loop may be under heavy load.`,
    );
  } else {
    console.log(`Health:         EXCELLENT (sub-100ms response)`);
  }

  client.close();
}

if (import.meta.main) {
  main().catch((err) => {
    console.error(err.message || err);
    process.exit(1);
  });
}
