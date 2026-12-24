// Formats, prompts, grading and statistics. Nothing here calls a model.

import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { clone, largeScreen, TASKS } from "./tasks.mjs";

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const SIDES = ["top", "right", "bottom", "left"];

// Slimmed JSON: minified, and a four-sided padding is [top, right, bottom,
// left]. Stored documents already leave out nulls and defaults.
function slim(v) {
  if (Array.isArray(v)) return v.map(slim);
  if (!isObject(v)) return v;
  return Object.fromEntries(Object.entries(v).map(([k, x]) => {
    const four = k === "padding" && isObject(x) && Object.keys(x).length === 4 && SIDES.every((s) => s in x);
    return [k, four ? SIDES.map((s) => x[s]) : slim(x)];
  }));
}

function unslim(v) {
  if (Array.isArray(v)) return v.map(unslim);
  if (!isObject(v)) return v;
  return Object.fromEntries(Object.entries(v).map(([k, x]) =>
    [k, k === "padding" && Array.isArray(x) && x.length === 4 ? Object.fromEntries(SIDES.map((s, i) => [s, x[i]])) : unslim(x)]));
}

/** `toon` is the @toon-format/toon module. */
export const formats = (toon) => ({
  indented: { note: "The document is JSON.", write: (d) => JSON.stringify(d, null, 2), read: JSON.parse },
  minified: { note: "The document is JSON.", write: (d) => JSON.stringify(d), read: JSON.parse },
  slimmed: {
    note: "The document is JSON. A padding written as a list is [top, right, bottom, left].",
    write: (d) => JSON.stringify(slim(d)), read: (t) => unslim(JSON.parse(t)),
  },
  toon: {
    note: "The document is TOON (Token-Oriented Object Notation): nesting is by indentation, and `name[N]` starts a list of N items.",
    write: (d) => toon.encode(d), read: (t) => toon.decode(t),
  },
});

export const BASELINE = "minified";

// ---- Prompts -----------------------------------------------------------------

const RULES = `You work on screens in a design tool. A screen is a tree of layers. Its main tree is the base design, for the narrowest size. \`breakpoints\` lists what changes on wider ones: each has \`overrides\`, from a layer's id to the fields that change. Overrides apply from that breakpoint up, so \`lg\` also has the changes from \`md\` unless it changes them again. A field that is not overridden keeps its base value.`;

export const EDIT_TOOL = {
  name: "edit_document",
  description:
    "Change the document by replacing text. Each old_text must occur exactly once in the document, character for character, at the time its edit is applied. Edits are applied in order. If one can't be applied, or the result is not a valid screen, nothing changes and the problem is returned.",
  input_schema: {
    type: "object",
    properties: {
      edits: {
        type: "array",
        items: {
          type: "object",
          properties: { old_text: { type: "string" }, new_text: { type: "string" } },
          required: ["old_text", "new_text"],
          additionalProperties: false,
        },
      },
    },
    required: ["edits"],
    additionalProperties: false,
  },
};

const ANSWER = {
  type: "json_schema",
  schema: {
    type: "object",
    properties: { answer: { type: "array", items: { type: "string" } } },
    required: ["answer"],
    additionalProperties: false,
  },
};

export const MAX_TOKENS = 16000;
export const ATTEMPTS = 3;

/** The parameters of a task's first request. */
export function firstRequest(model, effort, format, text, task) {
  const job = task.kind === "read"
    ? "Answer the question about the document. Give the answer as a list of strings, with one string per item, and only what was asked for. The order does not matter."
    : `Make the requested change with the ${EDIT_TOOL.name} tool, in one call if you can. Change nothing else.`;
  return {
    model,
    max_tokens: MAX_TOKENS,
    system: `${RULES}\n\n${format.note}\n\n${job}`,
    messages: [{ role: "user", content: `<document>\n${text}\n</document>\n\n${task.ask}` }],
    output_config: { effort, ...(task.kind === "read" && { format: ANSWER }) },
    ...(task.kind === "edit" && { tools: [EDIT_TOOL] }),
  };
}

// ---- Grading -----------------------------------------------------------------

/** Order doesn't matter, and 480, "480" and "480.0" are the same number. */
export function sameAnswer(got, want) {
  const norm = (v) => {
    const s = String(v).trim();
    return s !== "" && Number.isFinite(Number(s)) ? String(Number(s)) : s;
  };
  const key = (list) => JSON.stringify([...new Set(list.map(norm))].sort());
  return Array.isArray(got) && got.length === new Set(got.map(norm)).size && key(got) === key(want);
}

export function sameData(a, b) {
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((x, i) => sameData(x, b[i]));
  if (!isObject(a)) return Object.is(a, b);
  const keys = Object.keys(a);
  return isObject(b) && keys.length === Object.keys(b).length && keys.every((k) => k in b && sameData(a[k], b[k]));
}

/** Applies a call's edits. Throws, with a message for the model, if one fails. */
export function applyEdits(text, input) {
  const ok = Array.isArray(input?.edits) && input.edits.length > 0 &&
    input.edits.every((x) => typeof x?.old_text === "string" && typeof x?.new_text === "string");
  if (!ok) throw new Error("`edits` must be a non-empty list of {old_text, new_text}.");
  input.edits.forEach(({ old_text, new_text }, i) => {
    const count = old_text === "" ? 0 : text.split(old_text).length - 1;
    if (count !== 1) throw new Error(`Edit ${i + 1}: old_text occurs ${count} times, not once. Nothing was changed.`);
    // A function, so that "$&" in new_text is not special.
    text = text.replace(old_text, () => new_text);
  });
  return text;
}

/** A throwaway copy of the starter with the large screen, for `screens` to check. */
export class Workspace {
  constructor(bin, starter) {
    this.bin = bin;
    this.dir = mkdtempSync(join(tmpdir(), "agent-format-"));
    cpSync(starter, this.dir, { recursive: true });
    writeFileSync(this.path("large"), JSON.stringify(largeScreen()));
    this.screens("fmt");
    this.docs = Object.fromEntries(["settings", "large"].map((s) => [s, this.load(s)]));
    this.originals = Object.fromEntries(["settings", "large"].map((s) => [s, readFileSync(this.path(s), "utf8")]));
    const problems = this.problems();
    if (problems.length) throw new Error(`the documents must be valid:\n${problems.join("\n")}`);
    this.expected = new Map(TASKS.map((t) => [t.id, t.kind === "read" ? t.answer(this.docs[t.screen]) : this.canonical(t)]));
  }
  path(screen) { return join(this.dir, "screens", `${screen}.json`); }
  load(screen) { return JSON.parse(readFileSync(this.path(screen), "utf8")); }
  close() { rmSync(this.dir, { recursive: true, force: true }); }

  screens(...args) {
    const run = spawnSync(this.bin, ["--json", "-C", this.dir, ...args], { encoding: "utf8" });
    if (run.error) throw run.error;
    return run;
  }

  problems() {
    const run = this.screens("validate");
    let out;
    try { out = JSON.parse(run.stdout); } catch { return [(run.stderr || run.stdout).trim()]; }
    if (!Array.isArray(out.diagnostics)) return [run.stdout.trim()];
    return out.diagnostics.filter((d) => d.severity === "error").map((d) => `${d.code}: ${d.message}`);
  }

  /** Writes a document, and returns its problems and its canonical form. */
  store(screen, doc) {
    try {
      writeFileSync(this.path(screen), JSON.stringify(doc));
      const problems = this.problems();
      if (problems.length) return { problems };
      const fmt = this.screens("fmt");
      if (fmt.status !== 0) return { problems: [(fmt.stderr || fmt.stdout).trim()] };
      return { problems: [], doc: this.load(screen) };
    } finally {
      writeFileSync(this.path(screen), this.originals[screen]);
    }
  }

  canonical(task) {
    const doc = clone(this.docs[task.screen]);
    task.apply(doc);
    const { problems, doc: stored } = this.store(task.screen, doc);
    if (problems.length) throw new Error(`${task.id} has an invalid right answer:\n${problems.join("\n")}`);
    if (sameData(stored, this.docs[task.screen])) throw new Error(`${task.id} changes nothing`);
    return stored;
  }

  /** What the edit tool returns: {error} for the model to fix, or {correct}. */
  edit(format, task, text, input) {
    let doc;
    try {
      const edited = applyEdits(text, input);
      try { doc = format.read(edited); } catch (err) { return { error: `The result can't be parsed: ${err.message}. Nothing was changed.` }; }
    } catch (err) {
      return { error: err.message };
    }
    const { problems, doc: stored } = this.store(task.screen, doc);
    if (problems.length) return { error: `The result is not valid. Nothing was changed.\n${problems.slice(0, 10).join("\n")}` };
    return { correct: sameData(stored, this.expected.get(task.id)) };
  }
}

// ---- Statistics --------------------------------------------------------------

// Seeded, so a report made twice from the same results is the same.
function random(seed) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

const mean = (list) => list.reduce((a, b) => a + b, 0) / list.length;

/**
 * Mean and 95% bootstrap interval. `perTask` has one number per task, its mean
 * over the runs: the runs of one task are alike, so counting them as separate
 * observations would make the intervals too narrow.
 */
export function interval(perTask, rounds = 10000) {
  const next = random(128);
  const means = Array.from({ length: rounds }, () => mean(perTask.map(() => perTask[Math.floor(next() * perTask.length)])));
  means.sort((a, b) => a - b);
  return { mean: mean(perTask), low: means[Math.floor(rounds * 0.025)], high: means[Math.ceil(rounds * 0.975) - 1] };
}

/** `rows`: {task, format, correct}. One number per task, in a fixed order. */
export function perTask(rows, format) {
  const by = Map.groupBy(rows.filter((r) => r.format === format), (r) => r.task);
  return new Map([...by].sort(([a], [b]) => (a < b ? -1 : 1)).map(([t, list]) => [t, mean(list.map((r) => Number(r.correct)))]));
}

/** `format` minus the baseline, paired by task. */
export function difference(rows, format, baseline = BASELINE) {
  const [a, b] = [perTask(rows, format), perTask(rows, baseline)];
  const shared = [...a.keys()].filter((t) => b.has(t));
  return shared.length ? interval(shared.map((t) => a.get(t) - b.get(t))) : null;
}
