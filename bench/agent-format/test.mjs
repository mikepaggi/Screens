// Checks the experiment without calling a model:
//   cargo build --release -p screens-cli
//   MODULES=DIR node --test bench/agent-format/test.mjs
// DIR holds the libraries that run.mjs needs. BIN is another `screens` to use.

import assert from "node:assert/strict";
import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { applyEdits, difference, firstRequest, formats as makeFormats, interval, sameAnswer, sameData, Workspace } from "./core.mjs";
import { commandFor, toMessage } from "./claude-code.mjs";
import { runModel } from "./runner.mjs";
import { clone, EDITS, find, QUESTIONS, TASKS } from "./tasks.mjs";

const root = fileURLToPath(new URL("../..", import.meta.url));
const from = createRequire(resolve(process.env.MODULES ?? ".", "package.json"));
const formats = makeFormats(await import(pathToFileURL(from.resolve("@toon-format/toon"))));
const workspace = new Workspace(resolve(process.env.BIN ?? join(root, "target/release/screens")), join(root, "examples/starter.screens"));
after(() => workspace.close());

const task = (id) => TASKS.find((t) => t.id === id);
const replaceAll = (format, screen, doc) => ({ edits: [{ old_text: format.write(workspace.docs[screen]), new_text: format.write(doc) }] });

test("there are 30 questions and 20 edits, half on each screen", () => {
  assert.equal(QUESTIONS.length, 30);
  assert.equal(EDITS.length, 20);
  assert.equal(new Set(TASKS.map((t) => t.id)).size, 50);
  for (const list of [QUESTIONS, EDITS]) assert.equal(list.filter((t) => t.screen === "large").length, list.length / 2);
});

test("every format reads back unchanged and differs from the others", () => {
  for (const [screen, doc] of Object.entries(workspace.docs)) {
    for (const [name, f] of Object.entries(formats)) assert.ok(sameData(f.read(f.write(doc)), doc), `${name} ${screen}`);
    assert.equal(new Set(Object.values(formats).map((f) => f.write(doc))).size, 4, screen);
  }
});

test("answers worked out by hand match the computed ones", () => {
  const by = {
    "settings-read-secondary-md": ["account-heading", "app-heading"],
    "settings-read-text-size-value": ["Default"],
    "settings-read-app-rows": ["notifications", "appearance", "text-size"],
    "settings-read-page-top-lg": ["{space.3xl}"],
    "settings-read-page-top-base": ["{space.2xl}"],
    "settings-read-sign-out-md": ["480"],
    "settings-read-top-lg": ["560"],
    "settings-read-a11y-hidden": ["divider-account-1", "divider-app-1", "divider-app-2"],
    "settings-read-heading-parent": ["app-section"],
    "settings-read-sign-out-component": ["button"],
    "settings-read-app-section-gap": ["{space.sm}"],
    "settings-read-width-changes": ["page", "top", "sign-out"],
    "settings-read-instance-count": ["7"],
    "settings-read-page-justify": ["space-between"],
    "settings-read-headings": ["account-heading", "app-heading"],
    "large-read-body-primary-md": ["body-5", "body-8", "body-16", "body-21", "body-27", "body-38", "body-49"],
    "large-read-row-md": ["card-4", "card-19", "card-33"],
    "large-read-row-lg": ["card-4", "card-26", "card-33"],
    "large-read-hidden-lg": ["card-12", "card-40"],
    "large-read-after-28": ["card-30"],
    "large-read-card-count": ["50"],
    "large-read-fill-and-variant": ["card-3"],
  };
  for (const [id, want] of Object.entries(by)) assert.ok(sameAnswer(want, workspace.expected.get(id)), `${id}: ${workspace.expected.get(id)}`);
});

test("questions have an answer, and a wrong or padded one fails", () => {
  for (const t of QUESTIONS) {
    const want = workspace.expected.get(t.id);
    assert.ok(want.length > 0 && want.every((x) => x !== undefined), t.id);
    assert.ok(sameAnswer(want.map(String).reverse(), want), t.id);
    assert.ok(!sameAnswer([], want), t.id);
    assert.ok(!sameAnswer([...want, "extra"], want), t.id);
    assert.ok(!sameAnswer(null, want), t.id);
  }
  assert.ok(sameAnswer(["480.0"], [480]));
});

test("the right edit passes in every format, and one with another change does not", () => {
  for (const [name, f] of Object.entries(formats)) {
    for (const t of EDITS) {
      const text = f.write(workspace.docs[t.screen]);
      const right = clone(workspace.docs[t.screen]);
      t.apply(right);
      assert.deepEqual(workspace.edit(f, t, text, replaceAll(f, t.screen, right)), { correct: true }, `${name} ${t.id}`);
    }
    const t = task("settings-edit-gap");
    const wrong = clone(workspace.docs.settings);
    t.apply(wrong);
    find(wrong, "name").props.value = "Someone else";
    assert.deepEqual(workspace.edit(f, t, f.write(workspace.docs.settings), replaceAll(f, "settings", wrong)), { correct: false });
  }
});

test("what can't be applied, parsed or validated goes back to the model", () => {
  const f = formats.indented;
  const t = task("settings-edit-gap");
  const text = f.write(workspace.docs.settings);
  const error = (edits) => workspace.edit(f, t, text, { edits }).error;
  assert.match(error([{ old_text: '"type"', new_text: "x" }]), /occurs \d+ times/);
  assert.match(error([{ old_text: "not there", new_text: "x" }]), /occurs 0 times/);
  assert.match(error([{ old_text: '"id": "nav",', new_text: '"id": "nav"' }]), /can't be parsed/);
  assert.match(error([{ old_text: '"id": "nav"', new_text: '"id": "name"' }]), /not valid/);
  assert.match(error([]), /non-empty/);
  assert.match(workspace.edit(f, t, text, {}).error, /non-empty/);
  assert.equal(applyEdits("a b", { edits: [{ old_text: "a", new_text: "$&$&" }] }), "$&$& b");
});

test("an unknown field is never silently dropped and counted as right", () => {
  const t = task("settings-edit-gap");
  const doc = clone(workspace.docs.settings);
  t.apply(doc);
  find(doc, "nav").madeUp = 1;
  const f = formats.minified;
  assert.notEqual(workspace.edit(f, t, f.write(workspace.docs.settings), replaceAll(f, "settings", doc)).correct, true);
});

test("intervals are paired by task", () => {
  const rows = Array.from({ length: 20 }, (_, i) => [
    { task: `t${i}`, format: "minified", correct: i % 2 === 0 },
    { task: `t${i}`, format: "toon", correct: i % 2 === 0 },
  ]).flat();
  assert.deepEqual(difference(rows, "toon"), { mean: 0, low: 0, high: 0 });
  const half = interval(Array.from({ length: 20 }, (_, i) => i % 2));
  assert.ok(half.low > 0.2 && half.low < 0.35 && half.high > 0.65 && half.high < 0.8, JSON.stringify(half));
});

// A stand-in for the SDK. `reply` gets each request's parameters.
function fakeClient(reply) {
  const batches = [];
  return {
    batches,
    messages: { batches: {
      create: async ({ requests }) => ({ id: `b${batches.push(requests) - 1}` }),
      retrieve: async () => ({ processing_status: "ended" }),
      results: async (id) => batches[id.slice(1)].map(({ custom_id, params }) => {
        const message = reply(params);
        return { custom_id, result: message ? { type: "succeeded", message } : { type: "expired" } };
      }).reverse(),
    } },
  };
}
const usage = { input_tokens: 1000, output_tokens: 100 };
const say = (answer) => ({ stop_reason: "end_turn", usage, content: [{ type: "text", text: JSON.stringify({ answer }) }] });
const call = (edits) => ({ stop_reason: "tool_use", usage, content: [{ type: "thinking", thinking: "", signature: "s" }, { type: "tool_use", id: "c1", name: "edit_document", input: { edits } }] });

/** Runs a small experiment, then `body` with its result. `start: false` leaves the first run to `body`. */
async function simulate(reply, { start = true, ...extra }, body) {
  const dir = mkdtempSync(join(tmpdir(), "agent-format-test-"));
  const client = fakeClient(reply);
  const go = (more) => runModel({
    client, dir, model: "fake", effort: "medium", price: { input: 1, output: 5 }, formats: { minified: formats.minified },
    workspace, tasks: [task("settings-read-top-lg"), task("settings-edit-width-lg")], runs: 2, budget: 100, countTokens: (t) => t.length, poll: 0, ...extra, ...more,
  });
  try { await body(start ? await go() : null, go, client, dir); } finally { rmSync(dir, { recursive: true, force: true }); }
}
const good = { old_text: '"sign-out":{"width":560}', new_text: '"sign-out":{"width":600}' };

test("a failed edit is retried with its error and the reply unchanged, and costs are added up", async () => {
  await simulate((p) => (p.tools ? call([p.messages.length > 1 ? good : { old_text: "nope", new_text: "" }]) : say(["560"])), {},
    async ({ rows, spent, stopped }, go, client) => {
      assert.equal(stopped, null);
      const edit = rows.find((r) => r.kind === "edit");
      assert.deepEqual([edit.correct, edit.firstTry, edit.attempts, edit.toolCalls, edit.input, edit.failure], [true, false, 2, 2, 2000, undefined]);
      assert.ok(rows.filter((r) => r.kind === "read").every((r) => r.correct && r.attempts === 1));
      const [ask, reply, result] = client.batches[1][0].params.messages;
      assert.equal(ask.role, "user");
      assert.equal(reply.content[0].type, "thinking");
      assert.deepEqual([result.content[0].tool_use_id, result.content[0].is_error], ["c1", true]);
      assert.ok(Math.abs(spent - 6 * 0.0015) < 1e-9);
      // Again from what was saved: nothing is sent, and the result is the same.
      const again = await go();
      assert.equal(client.batches.length, 4);
      assert.deepEqual([again.rows, again.spent], [rows, spent]);
    });
});

test("errors every time, no call and expired calls are told apart", async () => {
  await simulate((p) => (p.tools ? call([{ old_text: "nope", new_text: "" }]) : null), { runs: 1 }, ({ rows }) => {
    const [read, edit] = rows;
    assert.deepEqual([read.ungraded, read.failure], [true, "expired"]);
    assert.deepEqual([edit.correct, edit.attempts, edit.failure, edit.errors.length], [false, 3, "gave up after errors", 3]);
  });
  await simulate((p) => (p.tools ? say([]) : say(["1"])), { runs: 1 }, ({ rows }) => {
    assert.deepEqual(rows.map((r) => r.failure), ["wrong answer", "no tool call"]);
  });
});

test("a batch that fails completely is reported, and sent again next time", async () => {
  let broken = true;
  const reply = (p) => (broken ? null : p.tools ? call([good]) : say(["560"]));
  await simulate(reply, { start: false, runs: 1 }, async (_, go, client) => {
    await assert.rejects(go(), /every request failed/);
    broken = false;
    assert.ok((await go()).rows.every((r) => r.correct));
    assert.equal(client.batches.length, 2);
  });
});

test("requests and replies survive the trip through Claude Code", () => {
  const t = task("settings-edit-gap");
  const params = firstRequest("m", "medium", formats.minified, "DOC", t);
  const out = { usage: { input_tokens: 1, cache_read_input_tokens: 2, cache_creation_input_tokens: 3, output_tokens: 4 }, structured_output: { edits: [good] } };
  const message = toMessage(out, params);
  assert.deepEqual([message.stop_reason, message.content[0].input, message.usage.input_tokens], ["tool_use", { edits: [good] }, 6]);
  const retry = { ...params, messages: [...params.messages, { role: "assistant", content: message.content },
    { role: "user", content: [{ type: "tool_result", tool_use_id: "edit", is_error: true, content: "Edit 1 broke" }] }] };
  const { prompt, args } = commandFor(retry);
  for (const part of ["DOC", t.ask, "You tried these edits", "Edit 1 broke"]) assert.ok(prompt.includes(part), part);
  assert.equal(args[args.indexOf("--tools") + 1], "");
  const read = firstRequest("m", "medium", formats.minified, "DOC", task("settings-read-top-lg"));
  assert.equal(toMessage({ ...out, structured_output: { answer: ["560"] } }, read).content[0].text, '{"answer":["560"]}');
});

test("a batch that could go past the budget is not sent", async () => {
  await simulate(() => say(["560"]), { budget: 0.01 }, ({ rows, spent, stopped }, _go, client, dir) => {
    assert.match(stopped, /could cost up to/);
    assert.deepEqual([rows.length, spent, client.batches.length, readdirSync(dir).length], [0, 0, 0, 0]);
  });
});
