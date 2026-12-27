// Checks the tasks and the grading without running an agent:
//   cargo build --release -p screens-cli
//   node --test bench/agent-tasks/test.mjs
// BIN is another `screens` to use.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { readLog } from "./grade.mjs";
import { argsFor } from "./run.mjs";
import { setUp, TASKS } from "./tasks.mjs";

const bin = resolve(process.env.BIN ?? fileURLToPath(new URL("../../target/release/screens", import.meta.url)));
const dir = mkdtempSync(join(tmpdir(), "agent-tasks-"));
after(() => rmSync(dir, { recursive: true, force: true }));

for (const [id, task] of Object.entries(TASKS)) {
  test(`${id} starts from a committed project`, () => {
    const app = join(dir, id);
    const project = setUp(task, app, bin);
    assert.equal(execFileSync("git", ["-C", app, "status", "--porcelain"], { encoding: "utf8" }), "");
    const checked = JSON.parse(spawnSync(bin, ["-C", project, "--json", "validate"], { encoding: "utf8" }).stdout);
    const codes = checked.diagnostics.map((d) => d.code);
    if (id === "review") assert.ok(codes.includes("a11y-no-heading"), codes.join());
    else assert.deepEqual(checked.diagnostics, []);
  });
}

test("agents get the MCP server alone, and Write only for code", () => {
  const tools = (task) => { const a = argsFor(task, "m", "screens", "p"); return a[a.indexOf("--tools") + 1]; };
  assert.equal(tools(TASKS.signin), "");
  assert.equal(tools(TASKS.code), "Write");
  for (const flag of ["--strict-mcp-config", "--disable-slash-commands"]) assert.ok(argsFor(TASKS.signin, "m", "screens", "p").includes(flag));
});

test("a log gives calls, refusals and tokens, even when it was cut off", () => {
  const lines = [
    { type: "assistant", message: { content: [{ type: "tool_use", id: "1", name: "mcp__screens__screens_set", input: {} }] } },
    { type: "user", message: { content: [{ type: "tool_result", tool_use_id: "1", is_error: true, content: [{ type: "text", text: "no" }] }] } },
    { type: "result", subtype: "success", num_turns: 2, result: "Done", usage: { input_tokens: 1, cache_read_input_tokens: 10, cache_creation_input_tokens: 5, output_tokens: 7 } },
  ].map((l) => JSON.stringify(l));
  const whole = readLog(lines.join("\n"));
  assert.deepEqual(whole, {
    status: "success", turns: 2, tokens: { input: 16, output: 7 }, calls: { set: 1 },
    refused: [{ tool: "set", message: "no" }], final: "Done",
  });
  assert.equal(readLog(`${lines[0]}\n{"type":"us`).status, "stopped");
});
