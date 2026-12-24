#!/usr/bin/env node
// Measures how accurately models read and edit a screen in each format. The
// design and the rule for reading the result are in
// docs/decisions/agent-format.md.
//
// Install the libraries outside the repository and point --modules at them:
//   npm install --prefix DIR @toon-format/toon@4.4.0 gpt-tokenizer@4.1.2 @anthropic-ai/sdk@1.25.0
//   cargo build --release -p screens-cli
//
//   node bench/agent-format/run.mjs plan --modules DIR
//     The number of calls, their size and what they would cost. Calls nothing.
//   node bench/agent-format/run.mjs run --modules DIR --out DIR --budget USD
//     PAID. Sends the calls as message batches, with the SDK's usual
//     credentials. Never sends a batch that could take the total past --budget.
//     Run it again with the same --out to go on after stopping, or to print the
//     report again: replies are saved there and not paid for twice.
//
//   node bench/agent-format/run.mjs run --modules DIR --out DIR --plan
//     The same through Claude Code, on the claude.ai plan it is signed in with.
//     Not billed, but it uses the plan's limits. --task ID (repeatable) runs
//     only those tasks, for a pilot.
//
// Only the starter project and a generated screen are sent to the model.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { ATTEMPTS, BASELINE, difference, firstRequest, formats as makeFormats, interval, perTask, Workspace } from "./core.mjs";
import { ceiling, cost, runModel } from "./runner.mjs";
import { checkPlan, claudeCode } from "./claude-code.mjs";
import { TASKS as ALL } from "./tasks.mjs";

const { values: opt, positionals: [command] } = parseArgs({
  allowPositionals: true,
  options: {
    modules: { type: "string", default: "." },
    bin: { type: "string", default: "target/release/screens" },
    starter: { type: "string", default: "examples/starter.screens" },
    model: { type: "string", multiple: true, default: ["claude-opus-5-6", "claude-sonnet-5-6"] },
    effort: { type: "string", default: "medium" },
    runs: { type: "string", default: "5" },
    out: { type: "string" },
    budget: { type: "string" },
    plan: { type: "boolean", default: false },
    task: { type: "string", multiple: true },
  },
});

// US dollars for a million tokens in a message batch, half the usual price.
// From https://platform.claude.com/docs/en/about-claude/pricing on 2026-12-24.
const PRICES = {
  "claude-opus-5-6": { input: 2, output: 10 },
  "claude-sonnet-5-6": { input: 1, output: 5 },
  "claude-haiku-5-5": { input: 0.05, output: 0.25 },
};

const die = (message) => { console.error(message); process.exit(2); };
if (!["plan", "run"].includes(command)) die("Use: run.mjs plan | run. The top of the file explains both.");
const TASKS = opt.task ? ALL.filter((t) => opt.task.includes(t.id)) : ALL;
if (opt.task && TASKS.length !== new Set(opt.task).size) die("--task: no such task.");
const runs = Number(opt.runs);
if (!Number.isInteger(runs) || runs < 1) die("--runs must be a whole number above 0.");
for (const m of opt.model) if (!PRICES[m]) die(`No price for ${m}. Add it to PRICES.`);

const from = createRequire(resolve(opt.modules, "package.json"));
const load = async (name) => import(pathToFileURL(from.resolve(name)));
const formats = makeFormats(await load("@toon-format/toon"));
const { countTokens } = await load("gpt-tokenizer/encoding/o200k_base");
// Claude counted up to 1.6 times as many tokens as o200k_base on our screens.
const claudeTokens = (text) => Math.ceil(countTokens(text) * 1.6);

const workspace = new Workspace(resolve(opt.bin), opt.starter);
process.on("exit", () => workspace.close());

const table = (head, rows) =>
  [head, head.map((_, i) => (i ? "---:" : "---")), ...rows].map((r) => `| ${r.join(" | ")} |`).join("\n");
const percent = (x) => `${(x * 100).toFixed(1)}%`;
const points = (d) => (d ? `${(d.mean * 100).toFixed(1)} (${(d.low * 100).toFixed(1)} to ${(d.high * 100).toFixed(1)})` : "-");

if (command === "plan") {
  const sizes = Object.fromEntries(Object.entries(formats).map(([name, format]) => [name, ["read", "edit"].map((kind) =>
    TASKS.filter((t) => t.kind === kind).reduce((sum, t) =>
      sum + claudeTokens(JSON.stringify(firstRequest("", opt.effort, format, format.write(workspace.docs[t.screen]), t))), 0))]));
  console.log(table(["Format", "Reading, tokens in", "Editing, tokens in"], Object.entries(sizes).map(([n, s]) => [n, ...s])));
  const input = Object.values(sizes).flat().reduce((a, b) => a + b, 0) * runs;
  const calls = TASKS.length * Object.keys(formats).length * runs;
  console.log(`\n${calls} calls for each model, before retries. Cost by tokens out for a call (thinking included):\n`);
  const outs = [1000, 2000, 4000];
  const one = Object.values(formats).flatMap((f) => TASKS.map((t) => firstRequest("", opt.effort, f, f.write(workspace.docs[t.screen]), t)));
  console.log(table(["Model", ...outs.map(String), "Most one batch can cost"], opt.model.map((m) =>
    [m, ...outs.map((o) => `$${cost(PRICES[m], { input_tokens: input, output_tokens: calls * o }).toFixed(2)}`),
      `$${ceiling(PRICES[m], one, claudeTokens).toFixed(2)}`])));
  console.log("\nA batch is only sent if the budget still covers the most it can cost, so allow for that on top.");
  console.log(`An edit that can't be applied is tried up to ${ATTEMPTS} times, which adds to this.`);
} else {
  const budget = opt.plan ? Infinity : Number(opt.budget);
  if (!opt.out || !(budget > 0)) die("run needs --out DIR, and --budget USD or --plan.");
  mkdirSync(opt.out, { recursive: true });
  // Results from one setup must not be mixed with those from another.
  const setup = JSON.stringify({ effort: opt.effort, ...(opt.plan && { through: "Claude Code" }), requests: Object.values(formats).flatMap((f) =>
    TASKS.map((t) => firstRequest("", opt.effort, f, f.write(workspace.docs[t.screen]), t))) });
  const setupFile = join(opt.out, "setup.json");
  if (!existsSync(setupFile)) writeFileSync(setupFile, setup);
  else if (readFileSync(setupFile, "utf8") !== setup) die(`${opt.out} has results for other tasks, formats or effort. Use another folder.`);

  let client;
  if (opt.plan) {
    console.error(`Using the ${checkPlan()} plan through Claude Code.`);
    client = claudeCode({ dir: opt.out, log: (m) => console.error(m) });
  } else {
    client = new (await load("@anthropic-ai/sdk")).default();
  }
  const rows = [];
  let spent = 0;
  for (const model of opt.model) {
    const result = await runModel({
      client, dir: opt.out, model, effort: opt.effort, price: PRICES[model], formats, workspace,
      tasks: TASKS, runs, budget, spent, countTokens: claudeTokens, log: (m) => console.error(m),
    });
    rows.push(...result.rows);
    spent = result.spent;
    if (result.stopped) { console.error(`Stopped: ${result.stopped}.`); break; }
  }
  writeFileSync(join(opt.out, "rows.json"), JSON.stringify(rows, null, 1));
  report(rows);
  console.log(opt.plan ? `\nNot billed. The same tokens in API batches: $${spent.toFixed(2)}` : `\nSpent: $${spent.toFixed(2)}`);
}

function report(rows) {
  const graded = rows.filter((r) => !r.ungraded);
  if (rows.length > graded.length) console.log(`Not graded (refused, expired or failed calls): ${rows.length - graded.length} of ${rows.length}\n`);
  const models = [...new Set(graded.map((r) => r.model))];
  for (const model of [...models, ...(models.length > 1 ? ["all models"] : [])]) {
    for (const kind of ["read", "edit"]) {
      const part = graded.filter((r) => r.kind === kind && (model === "all models" || r.model === model));
      const lines = Object.keys(formats).filter((f) => part.some((r) => r.format === f)).map((f) => {
        const mine = part.filter((r) => r.format === f);
        const mean = (key) => mine.reduce((sum, r) => sum + Number(r[key]), 0) / mine.length;
        const ci = interval([...perTask(part, f).values()]);
        return [f, mine.length, `${percent(ci.mean)} (${percent(ci.low)} to ${percent(ci.high)})`,
          f === BASELINE ? "-" : points(difference(part, f)),
          ...(kind === "edit" ? [percent(mean("firstTry")), mean("attempts").toFixed(2), mean("toolCalls").toFixed(2)] : []),
          Math.round(mean("input")), Math.round(mean("output"))];
      });
      console.log(`\n### ${model}, ${kind === "read" ? "reading" : "editing"}\n`);
      console.log(table(["Format", "Tasks run", "Correct (95%)", `Points against ${BASELINE} (95%)`,
        ...(kind === "edit" ? ["Right first time", "Attempts", "Tool calls"] : []), "Tokens in", "Tokens out"], lines));
    }
  }
}
