// Runs the experiment through a client with the shape of the Anthropic SDK's.
// Everything a model returned is saved before it is graded, so stopping loses
// nothing, and grading again costs nothing.

import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ATTEMPTS, firstRequest, MAX_TOKENS, sameAnswer } from "./core.mjs";

const save = (path, data) => {
  writeFileSync(`${path}.tmp`, JSON.stringify(data));
  renameSync(`${path}.tmp`, path);
};
const read = (path) => (existsSync(path) ? JSON.parse(readFileSync(path, "utf8")) : null);

/** The most a batch of these requests can cost: every reply as long as allowed. */
export const ceiling = (price, requests, countTokens) =>
  requests.reduce((sum, params) => sum + cost(price, { input_tokens: countTokens(JSON.stringify(params)), output_tokens: MAX_TOKENS }), 0);

export const cost = (price, usage) => (usage.input_tokens * price.input + usage.output_tokens * price.output) / 1e6;

/** Sends one batch, or picks up one that an earlier run sent, and saves its results. */
async function batch(client, dir, name, requests, { poll, log }) {
  const done = join(dir, `${name}.results.json`);
  const saved = read(done);
  if (saved) return saved;
  if (client.send) {
    const results = await client.send(name, requests);
    save(done, results);
    return results;
  }
  const sent = join(dir, `${name}.batch.json`);
  let id = read(sent)?.id;
  if (!id) {
    ({ id } = await client.messages.batches.create({ requests }));
    save(sent, { id });
  }
  log(`${name}: ${requests.length} requests, ${id}`);
  while ((await client.messages.batches.retrieve(id)).processing_status !== "ended") {
    await new Promise((r) => setTimeout(r, poll));
  }
  const results = {};
  for await (const item of await client.messages.batches.results(id)) results[item.custom_id] = item.result;
  const all = Object.values(results);
  if (!all.some((r) => r.type === "succeeded")) {
    // Not billed. Forget its id, so that the next run sends it again.
    save(sent, { id: null });
    throw new Error(`${name}: every request failed: ${JSON.stringify(all[0]?.error ?? all[0]?.type)}`);
  }
  save(done, results);
  return results;
}

const toolCalls = (message) => message.content.filter((b) => b.type === "tool_use");

/** Grades one reply. Returns {done, ...} or {next: the messages that ask again}. */
function grade(workspace, format, task, text, message) {
  if (task.kind === "read") {
    if (message.stop_reason !== "end_turn") return { done: true, correct: false, failure: message.stop_reason };
    let answer = null;
    try {
      answer = JSON.parse(message.content.filter((b) => b.type === "text").map((b) => b.text).join("")).answer;
    } catch { /* not JSON: a wrong answer */ }
    const correct = sameAnswer(answer, workspace.expected.get(task.id));
    return { done: true, correct, answer, ...(!correct && { failure: "wrong answer" }) };
  }
  const calls = toolCalls(message);
  if (message.stop_reason !== "tool_use" || !calls.length) {
    return { done: true, correct: false, failure: message.stop_reason === "end_turn" ? "no tool call" : message.stop_reason };
  }
  // Several calls in one reply count as one change, all or nothing.
  const input = { edits: calls.flatMap((c) => (Array.isArray(c.input?.edits) ? c.input.edits : [null])) };
  const result = workspace.edit(format, task, text, input);
  if (!result.error) return { done: true, correct: result.correct, ...(!result.correct && { failure: "wrong result" }) };
  return {
    done: false, correct: false, failure: "gave up after errors", error: result.error,
    next: [
      { role: "assistant", content: message.content },
      { role: "user", content: calls.map((c) => ({ type: "tool_result", tool_use_id: c.id, is_error: true, content: result.error })) },
    ],
  };
}

/**
 * One model, every task, format and run. Returns {rows, spent, stopped}. Before
 * each batch, `ceiling` says the most it can cost. A batch that could take the
 * total past `budget` is not sent.
 */
export async function runModel({ client, dir, model, effort, price, formats, workspace, tasks, runs, budget, spent = 0, countTokens, poll = 30000, log = () => {} }) {
  mkdirSync(dir, { recursive: true });
  const rows = [];
  for (let run = 1; run <= runs; run++) {
    let open = Object.entries(formats).flatMap(([name, format]) => tasks.map((task) => {
      const text = format.write(workspace.docs[task.screen]);
      return {
        row: { model, run, format: name, task: task.id, kind: task.kind, attempts: 0, toolCalls: 0, input: 0, output: 0, correct: false },
        format, task, text, params: firstRequest(model, effort, format, text, task),
      };
    }));
    rows.push(...open.map((x) => x.row));
    for (let attempt = 1; attempt <= ATTEMPTS && open.length; attempt++) {
      const name = `${model}-run${run}-attempt${attempt}`;
      const sent = read(join(dir, `${name}.batch.json`))?.id || existsSync(join(dir, `${name}.results.json`));
      const most = ceiling(price, open.map((x) => x.params), countTokens);
      if (!sent && spent + most > budget) {
        // A run without all of its attempts would count unfinished edits as wrong.
        return { rows: rows.filter((r) => r.run < run), spent, stopped: `${name} could cost up to $${most.toFixed(2)}, and $${spent.toFixed(2)} of $${budget} is spent` };
      }
      const requests = open.map((x, i) => ({ custom_id: `r${i}`, params: x.params }));
      const results = await batch(client, dir, name, requests, { poll, log });
      open = open.filter((x, i) => {
        const result = results[`r${i}`];
        x.row.attempts = attempt;
        if (result?.type !== "succeeded") {
          // Not the model's doing, so it isn't graded.
          Object.assign(x.row, { failure: result?.type ?? "missing", ungraded: true });
          return false;
        }
        const { message } = result;
        x.row.input += message.usage.input_tokens;
        x.row.output += message.usage.output_tokens;
        x.row.toolCalls += toolCalls(message).length;
        spent += cost(price, message.usage);
        const { done, next, error, ...graded } = grade(workspace, x.format, x.task, x.text, message);
        delete x.row.failure;
        Object.assign(x.row, graded);
        if (message.stop_reason === "refusal") x.row.ungraded = true;
        if (attempt === 1) x.row.firstTry = graded.correct;
        if (error) (x.row.errors ??= []).push(error);
        if (done) return false;
        x.params = { ...x.params, messages: [...x.params.messages, ...next] };
        return true;
      });
      log(`${name}: $${spent.toFixed(2)} spent so far`);
    }
  }
  return { rows, spent, stopped: null };
}
