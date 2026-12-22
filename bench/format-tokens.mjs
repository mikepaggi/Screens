#!/usr/bin/env node
// Counts what screens, components, tokens and MCP replies cost in tokens, as
// JSON and as the alternatives compared in docs/decisions/agent-format.md.
//
// Install the libraries outside the repository and point --modules at them:
//   npm install --prefix DIR @toon-format/toon@4.4.0 yaml@2.9.1 json5@2.2.3 \
//     gpt-tokenizer@4.1.2 @anthropic-ai/tokenizer@0.0.4
//   node bench/format-tokens.mjs --modules DIR --bin target/release/screens \
//     --project examples/starter.screens --screen home [--json] [--dump DIR]
//
// Everything runs locally: no API key, and no project file leaves the machine.

import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const { values: opt } = parseArgs({
  options: {
    modules: { type: "string" },
    bin: { type: "string", default: "target/release/screens" },
    project: { type: "string", default: "examples/starter.screens" },
    screen: { type: "string", default: "home" },
    component: { type: "string", default: "button" },
    json: { type: "boolean", default: false },
    dump: { type: "string" },
  },
});

const from = createRequire(resolve(opt.modules ?? ".", "package.json"));
const load = async (name) => import(pathToFileURL(from.resolve(name)));
const toon = await load("@toon-format/toon");
const YAML = (await load("yaml")).default;
const JSON5 = (await load("json5")).default;
const o200k = await load("gpt-tokenizer/encoding/o200k_base");
const claude2 = (await load("@anthropic-ai/tokenizer")).default;

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const isEmpty = (v) => v === null || (typeof v === "object" && Object.keys(v).length === 0);

// Values that can go because a reader can put them back: null, {} and [] mean
// "absent", and these are the defaults of a resolved layer.
const DEFAULTS = { opacity: 1, radius: 0, clip: false };

function dropDefaults(v) {
  if (Array.isArray(v)) return v.map(dropDefaults);
  if (!isObject(v)) return v;
  const kept = Object.entries(v)
    .map(([k, x]) => [k, dropDefaults(x)])
    .filter(([k, x]) => !isEmpty(x) && DEFAULTS[k] !== x);
  return Object.fromEntries(kept);
}

// [x, y, w, h] and [top, right, bottom, left] instead of keyed objects, and
// {cols, rows} for lists of two or more flat objects with the same keys.
function pack(v) {
  if (Array.isArray(v)) {
    const keys = isObject(v[0]) ? Object.keys(v[0]) : [];
    const flat = (o) =>
      isObject(o) &&
      Object.keys(o).join() === keys.join() &&
      Object.values(o).every((x) => !isObject(x) && !(Array.isArray(x) && x.some(isObject)));
    if (v.length > 1 && keys.length && v.every(flat)) {
      return { cols: keys, rows: v.map((o) => Object.values(o)) };
    }
    return v.map(pack);
  }
  if (!isObject(v)) return v;
  for (const sides of [["x", "y", "w", "h"], ["top", "right", "bottom", "left"]]) {
    if (Object.keys(v).length === 4 && sides.every((s) => s in v)) return sides.map((s) => v[s]);
  }
  return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, pack(x)]));
}

const FORMATS = {
  "pretty JSON": (d) => JSON.stringify(d, null, 2),
  "minified JSON": (d) => JSON.stringify(d),
  "compact JSON": (d) => JSON.stringify(pack(dropDefaults(d))),
  YAML: (d) => YAML.stringify(d, { lineWidth: 0 }),
  JSON5: (d) => JSON5.stringify(d, null, 2),
  "minified JSON5": (d) => JSON5.stringify(d),
  TOON: (d) => toon.encode(d),
  "TOON, no defaults": (d) => toon.encode(dropDefaults(d)),
};

function mcp(calls) {
  const messages = [
    { id: 0, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "format-tokens", version: "0" } } },
    ...calls.map(([name, args], i) => ({ id: i + 1, method: "tools/call", params: { name, arguments: args } })),
  ];
  const input = messages.map((m) => JSON.stringify({ jsonrpc: "2.0", ...m })).join("\n");
  const run = spawnSync(opt.bin, ["mcp", "-C", opt.project], { input, encoding: "utf8", maxBuffer: 1 << 30 });
  if (run.status !== 0) throw new Error(run.stderr || String(run.error));
  return run.stdout.trim().split("\n").slice(1).map((line, i) => {
    const { result } = JSON.parse(line);
    if (result.isError) throw new Error(`${calls[i][0]}: ${result.content[0].text}`);
    return result.content[0].text;
  });
}

const file = (path) => readFileSync(join(opt.project, path), "utf8");
const samples = {
  [`file: screens/${opt.screen}.json`]: file(`screens/${opt.screen}.json`),
  [`file: components/${opt.component}.json`]: file(`components/${opt.component}.json`),
};
for (const name of readdirSync(join(opt.project, "tokens")).filter((n) => n.endsWith(".tokens.json"))) {
  samples[`file: tokens/${name}`] = file(`tokens/${name}`);
}
const calls = [
  ["screens_project", {}],
  ["screens_get_screen", { screen: opt.screen }],
  ["screens_inspect_screen", { screen: opt.screen }],
  ["screens_get_component", { component: opt.component }],
  ["screens_tokens", {}],
  ["screens_a11y", { screen: opt.screen }],
];
mcp(calls).forEach((text, i) => (samples[calls[i][0]] = text));

const results = [];
for (const [sample, text] of Object.entries(samples)) {
  const data = JSON.parse(text);
  const versions = { "as is": text };
  for (const [format, write] of Object.entries(FORMATS)) versions[format] = write(data);
  // A format that loses data would make its count meaningless.
  const same = (a) => JSON.stringify(a) === JSON.stringify(data);
  if (!same(toon.decode(versions.TOON))) throw new Error(`TOON changed ${sample}`);
  if (!same(YAML.parse(versions.YAML))) throw new Error(`YAML changed ${sample}`);
  if (!same(JSON5.parse(versions.JSON5))) throw new Error(`JSON5 changed ${sample}`);
  for (const [format, out] of Object.entries(versions)) {
    results.push({ sample, format, bytes: Buffer.byteLength(out), o200k: o200k.countTokens(out), claude2: claude2.countTokens(out) });
    if (opt.dump) {
      mkdirSync(opt.dump, { recursive: true });
      writeFileSync(join(opt.dump, `${sample}.${format}`.replace(/[^\w.-]+/g, "_")), out);
    }
  }
}

if (opt.json) {
  console.log(JSON.stringify(results, null, 2));
} else {
  const columns = ["as is", ...Object.keys(FORMATS)];
  for (const unit of ["o200k", "claude2", "bytes"]) {
    console.log(`\n${unit}\n\n| Sample | ${columns.join(" | ")} |\n| --- |${" ---: |".repeat(columns.length)}`);
    for (const sample of Object.keys(samples)) {
      const row = columns.map((f) => results.find((r) => r.sample === sample && r.format === f)[unit]);
      console.log(`| ${sample} | ${row.map((n) => n.toLocaleString("en-US")).join(" | ")} |`);
    }
  }
}
