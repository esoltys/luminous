// Runs the release verification suite sequentially, logging full output to a
// temp/scratch file and printing a concise one-line summary per step.
// Runs at below-normal process priority and caps parallel jobs/workers to half
// the logical CPUs by default so the desktop stays responsive.
// Usage: bun run scripts/verify-release.ts [--smoke] [--keep-going] [--jobs <n>] [--log <path>]
import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

interface Step {
  name: string;
  command: string;
  args: string[];
  cwd: string;
}

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const rootDir = path.resolve(__dirname, "..");
const srcTauriDir = path.join(rootDir, "src-tauri");

const argv = process.argv.slice(2);
const includeSmoke = argv.includes("--smoke");
const keepGoing = argv.includes("--keep-going");
const jobsIdx = argv.indexOf("--jobs");
const parsedJobs = jobsIdx !== -1 ? Number.parseInt(argv[jobsIdx + 1] ?? "", 10) : NaN;
const defaultJobs = Math.max(1, Math.floor(os.cpus().length / 2));
const jobs = Number.isFinite(parsedJobs) && parsedJobs > 0 ? parsedJobs : defaultJobs;
const logIdx = argv.indexOf("--log");
const logPath =
  logIdx !== -1 && argv[logIdx + 1]
    ? path.resolve(argv[logIdx + 1])
    : path.join(os.tmpdir(), "luminous-verify-release.log");

try {
  os.setPriority(os.constants.priority.PRIORITY_BELOW_NORMAL);
} catch {
  // Ignore if the environment disallows changing process priority.
}

const childEnv: NodeJS.ProcessEnv = {
  ...process.env,
  CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? String(jobs),
  RUST_TEST_THREADS: process.env.RUST_TEST_THREADS ?? String(jobs),
};

fs.mkdirSync(path.dirname(logPath), { recursive: true });
fs.writeFileSync(
  logPath,
  `Luminous release verification log (${new Date().toISOString()})\n` +
    `Root: ${rootDir}\n` +
    `Options: smoke=${includeSmoke}, keepGoing=${keepGoing}, jobs=${jobs}\n\n`,
);

const steps: Step[] = [
  { name: "fmt:check", command: "bun", args: ["run", "fmt:check"], cwd: rootDir },
  { name: "check", command: "bun", args: ["run", "check"], cwd: rootDir },
  { name: "lint:ast", command: "bun", args: ["run", "lint:ast"], cwd: rootDir },
  {
    name: "test:run",
    command: "bun",
    args: ["run", "test:run", "--", `--maxWorkers=${jobs}`],
    cwd: rootDir,
  },
  { name: "cargo test", command: "cargo", args: ["test", "--workspace"], cwd: rootDir },
  { name: "audit:cargo", command: "bun", args: ["run", "audit:cargo"], cwd: rootDir },
  {
    name: "cargo clippy",
    command: "cargo",
    args: ["clippy", "--all-targets", "--", "-D", "warnings"],
    cwd: srcTauriDir,
  },
];

if (includeSmoke) {
  steps.push({
    name: "smoke_test",
    command: "cargo",
    args: ["test", "--test", "smoke_test", "--", "--ignored", "--nocapture"],
    cwd: srcTauriDir,
  });
}

console.log(`Logging full output to: ${logPath}`);
console.log(`Throttling: below-normal priority, max ${jobs} parallel jobs/workers.`);
if (!includeSmoke) {
  console.log("Note: real-hardware smoke_test skipped (pass --smoke to include it).");
}

const failures: string[] = [];

for (const step of steps) {
  const started = Date.now();
  const cmdLabel = `${step.command} ${step.args.join(" ")}`;
  fs.appendFileSync(logPath, `\n=== ${step.name}: ${cmdLabel} (cwd: ${step.cwd}) ===\n`);

  const result = spawnSync(step.command, step.args, {
    cwd: step.cwd,
    env: childEnv,
    encoding: "utf-8",
    shell: process.platform === "win32",
    maxBuffer: 64 * 1024 * 1024,
  });

  if (result.stdout) fs.appendFileSync(logPath, result.stdout);
  if (result.stderr) fs.appendFileSync(logPath, result.stderr);
  if (result.error) fs.appendFileSync(logPath, `\n[spawn error] ${result.error.message}\n`);

  const elapsedSec = ((Date.now() - started) / 1000).toFixed(1);
  const ok = result.status === 0 && !result.error;

  if (ok) {
    console.log(`[PASS] ${step.name} (${elapsedSec}s)`);
  } else {
    console.log(`[FAIL] ${step.name} (exit=${result.status ?? "err"}, ${elapsedSec}s)`);
    failures.push(step.name);
    if (!keepGoing) {
      console.error(`\nStopped on failure. Full log: ${logPath}`);
      process.exit(result.status || 1);
    }
  }
}

if (failures.length > 0) {
  console.error(`\nVerification failed (${failures.join(", ")}). Full log: ${logPath}`);
  process.exit(1);
}

console.log(`\nAll ${steps.length} verification steps passed. Full log: ${logPath}`);
