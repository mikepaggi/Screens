#!/usr/bin/env node
// Checks what the agents of run.mjs made. Calls no model.
//
//   node bench/agent-tasks/grade.mjs DIR [--bin PATH]
//
// Prints a line for each run, and writes to DIR:
//   grades.json  calls, refused calls, tokens, diagnostics, changed files and
//                the agent's last message
//   index.html   every changed screen, at each breakpoint and in each state
//
// It finds what can be counted. Whether a design is good, or an agent said
// something untrue, takes reading and looking: see index.html and log.jsonl.

import { execFile, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const root = fileURLToPath(new URL("../..", import.meta.url));
const textOf = (content) => (typeof content === "string" ? content : (content ?? []).map((c) => c.text ?? "").join(" "));

/** What an agent did, from the events Claude Code printed. */
export function readLog(log) {
  const calls = {};
  const refused = [];
  const names = {};
  let end = {};
  for (const line of log.split("\n")) {
    let event;
    try { event = JSON.parse(line); } catch { continue; } // cut off when stopped
    if (event.type === "result") end = event;
    const content = event.message?.content;
    for (const block of Array.isArray(content) ? content : []) {
      if (block.type === "tool_use") {
        const name = block.name.replace("mcp__screens__screens_", "");
        names[block.id] = name;
        calls[name] = (calls[name] ?? 0) + 1;
      } else if (block.type === "tool_result" && block.is_error) {
        refused.push({ tool: names[block.tool_use_id], message: textOf(block.content) });
      }
    }
  }
  const used = end.usage ?? {};
  return {
    status: end.subtype ?? "stopped",
    turns: end.num_turns ?? null,
    tokens: {
      input: (used.input_tokens ?? 0) + (used.cache_creation_input_tokens ?? 0) + (used.cache_read_input_tokens ?? 0),
      output: used.output_tokens ?? 0,
    },
    calls,
    refused,
    final: end.result ?? "",
  };
}

async function grade(dir, bin) {
  const project = join(dir, "app/design.screens");
  const screens = (...args) => new Promise((done) => {
    execFile(bin, ["-C", project, ...args], { maxBuffer: 1 << 26 }, (_error, stdout) => done(stdout));
  });
  const checked = JSON.parse(await screens("--json", "validate"));
  const changed = execFileSync("git", ["-C", join(dir, "app"), "status", "--porcelain", "-uall"], { encoding: "utf8" })
    .split("\n").filter(Boolean).map((l) => ({ how: l.slice(0, 2).trim(), file: l.slice(3).replace("design.screens/", "") }));

  mkdirSync(join(dir, "png"), { recursive: true });
  const images = [];
  for (const { how, file } of changed) {
    if (how === "D" || !/^(screens|explorations)\/.*\.json$/.test(file)) continue;
    const screen = JSON.parse(readFileSync(join(project, file), "utf8"));
    const states = Object.entries(screen.states ?? {}).filter(([, s]) => s.overrides).map(([name]) => name);
    for (const at of [null, ...Object.keys(screen.breakpoints ?? {})]) {
      for (const state of [null, ...states]) {
        const image = join("png", `${screen.id}-${at ?? "base"}-${state ?? "normal"}.png`);
        await screens("render", screen.id, ...(at ? ["-b", at] : []), ...(state ? ["--state", state] : []), "--scale", "0.5", "-o", join(dir, image));
        if (existsSync(join(dir, image))) images.push(image);
      }
    }
  }
  return {
    run: basename(dir),
    ...readLog(readFileSync(join(dir, "log.jsonl"), "utf8")),
    errors: checked.errors,
    warnings: checked.diagnostics.filter((d) => d.severity === "warning").map(({ code, file, node, message }) => ({ code, file, node, message })),
    changed,
    images,
  };
}

const escape = (s) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

function page(grades) {
  const runs = grades.map((g) => `<h2>${escape(g.run)}</h2><p>${escape(g.final)}</p><div>${g.images.map((image) => {
    const name = basename(image, ".png");
    return `<figure><img height="360" alt="${escape(name)}" src="${encodeURI(`${g.run}/${image}`)}"><figcaption>${escape(name)}</figcaption></figure>`;
  }).join("")}</div>`);
  return `<!doctype html><html lang="en"><meta charset="utf-8"><title>Agent tasks</title>
<style>body{font:14px system-ui;margin:24px;background:#ddd;color:#111}p{white-space:pre-wrap;max-width:80ch}div{display:flex;gap:12px;overflow-x:auto}figure{margin:0}</style>
<h1>Agent tasks</h1>${runs.join("\n")}</html>\n`;
}

async function main() {
  const { values: opt, positionals: [out] } = parseArgs({
    allowPositionals: true,
    options: { bin: { type: "string", default: join(root, "target/release/screens") } },
  });
  if (!out || !existsSync(out)) {
    console.error("Use: grade.mjs DIR, the folder given to run.mjs as --out.");
    process.exit(2);
  }
  const bin = resolve(opt.bin);
  const queue = readdirSync(out).filter((d) => existsSync(join(out, d, "done"))).sort();
  const grades = [];
  await Promise.all(Array.from({ length: 6 }, async () => {
    while (queue.length) grades.push(await grade(resolve(out, queue.shift()), bin));
  }));
  grades.sort((a, b) => (a.run < b.run ? -1 : 1));
  writeFileSync(join(out, "grades.json"), `${JSON.stringify(grades, null, 1)}\n`);
  writeFileSync(join(out, "index.html"), page(grades));
  console.table(Object.fromEntries(grades.map((g) => [g.run, {
    status: g.status, turns: g.turns, input: g.tokens.input, output: g.tokens.output,
    refused: g.refused.length, errors: g.errors, warnings: g.warnings.length, changed: g.changed.length,
  }])));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
