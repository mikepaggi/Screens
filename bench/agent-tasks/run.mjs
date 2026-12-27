#!/usr/bin/env node
// Gives agents design tasks with only the Screens MCP server, to find where they
// fail. For https://github.com/mikepaggi/Screens/issues/224.
//
//   cargo build --release -p screens-cli
//
//   node bench/agent-tasks/run.mjs plan [--task ID] [--model ID] [--runs N]
//     Lists the runs. Starts nothing.
//   node bench/agent-tasks/run.mjs run --out DIR [--task ID] [--model ID] [--runs N]
//     Runs them through Claude Code, on the claude.ai plan it is signed in with.
//     Not billed, but EVERY RUN USES THE PLAN'S LIMITS, so start with a few.
//     Run it again with the same --out to go on: finished runs are kept.
//   node bench/agent-tasks/grade.mjs DIR
//     Checks what they made. Calls no model.
//
// --task and --model can be repeated. Keep DIR outside the repository, so that
// agents don't read its CLAUDE.md. Only the example projects are sent.

import { spawn } from "node:child_process";
import { createWriteStream, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { checkPlan, env } from "../agent-format/claude-code.mjs";
import { setUp, TASKS } from "./tasks.mjs";

const root = fileURLToPath(new URL("../..", import.meta.url));
const MINUTES = 15;

/** Claude Code's arguments: no settings, skills or tools but the MCP server's. */
export function argsFor(task, model, bin, project) {
  const mcp = { mcpServers: { screens: { command: bin, args: ["mcp", "-C", project] } } };
  return ["-p", "--model", model, "--mcp-config", JSON.stringify(mcp), "--strict-mcp-config",
    "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence",
    "--tools", task.writes ? "Write" : "", "--allowedTools", "mcp__screens",
    // Refuses anything else, or also lets it write files in its own folder.
    "--permission-mode", task.writes ? "acceptEdits" : "dontAsk",
    "--max-budget-usd", "4", "--output-format", "stream-json", "--verbose"];
}

async function run({ id, model, n }, out, bin) {
  const dir = join(out, `${id}-${model.replace(/^claude-/, "")}-${n}`);
  if (existsSync(join(dir, "done"))) return;
  if (existsSync(dir)) throw new Error(`${dir} is from a run that was stopped. Delete it to run it again.`);
  mkdirSync(dir, { recursive: true });
  const app = join(dir, "app");
  const project = setUp(TASKS[id], app, bin);
  const start = Date.now();
  const child = spawn("claude", argsFor(TASKS[id], model, bin, project), { cwd: app, env });
  child.stdout.pipe(createWriteStream(join(dir, "log.jsonl")));
  child.stderr.pipe(createWriteStream(join(dir, "err.txt")));
  child.stdin.on("error", () => {});
  child.stdin.end(TASKS[id].prompt);
  const timer = setTimeout(() => child.kill(), MINUTES * 60e3);
  const code = await new Promise((done, fail) => child.on("close", done).on("error", fail));
  clearTimeout(timer);
  writeFileSync(join(dir, "done"), String(code));
  console.log(`${id} ${model} ${n}: exit ${code}, ${Math.round((Date.now() - start) / 1000)} s`);
}

async function main() {
  const { values: opt, positionals: [command] } = parseArgs({
    allowPositionals: true,
    options: {
      task: { type: "string", multiple: true, default: Object.keys(TASKS) },
      model: { type: "string", multiple: true, default: ["claude-haiku-5-5", "claude-sonnet-5-6"] },
      runs: { type: "string", default: "1" },
      parallel: { type: "string", default: "3" },
      bin: { type: "string", default: join(root, "target/release/screens") },
      out: { type: "string" },
    },
  });
  const die = (message) => { console.error(message); process.exit(2); };
  if (!["plan", "run"].includes(command)) die("Use: run.mjs plan | run. The top of the file explains both.");
  for (const id of opt.task) if (!Object.hasOwn(TASKS, id)) die(`No task ${id}. There are: ${Object.keys(TASKS).join(", ")}.`);
  const [runs, parallel] = [opt.runs, opt.parallel].map(Number);
  if (![runs, parallel].every((n) => Number.isInteger(n) && n > 0)) die("--runs and --parallel must be whole numbers above 0.");

  const queue = [];
  for (let n = 1; n <= runs; n++) for (const id of opt.task) for (const model of opt.model) queue.push({ id, model, n });
  console.log(`${queue.length} agent runs: ${opt.task.length} tasks x ${opt.model.length} models x ${runs}`);
  if (command === "plan") {
    for (const id of opt.task) console.log(`\n${id} (${TASKS[id].from})\n  ${TASKS[id].prompt}`);
    return;
  }
  if (!opt.out) die("--out DIR is needed: where to keep the runs.");
  const out = resolve(opt.out);
  if (!relative(root, out).startsWith("..")) die("--out must be outside the repository, or agents would read its CLAUDE.md.");
  const bin = resolve(opt.bin);
  if (!existsSync(bin)) die(`${bin} is missing. Run: cargo build --release -p screens-cli`);
  checkPlan();
  await Promise.all(Array.from({ length: parallel }, async () => {
    while (queue.length) await run(queue.shift(), out, bin);
  }));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
