// Asks a fresh agent about a screen's states and behavior, given only its file.
// Runs on the claude.ai plan that Claude Code is signed in with.
//
//   node bench/screen-states/ask.mjs OUT_DIR [runs] [model...]
//
// `proposed` is rooms.json with states and behavior; `today` is the same screen
// as the multi-brand example has it. Neither comes with an explanation of the
// format. Replies are saved in OUT_DIR, so the grading can be read and repeated.

import { mkdirSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { checkPlan, claudeCode } from "../agent-format/claude-code.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const NONE = /not specified|(does not|doesn't) say/i;

/** Each question, and what a right answer has: for the proposal, then for today. */
const QUESTIONS = {
  states: ["Which states of the screen have a design in the file, besides the normal one? Their names, or NOT SPECIFIED.", /loading.*empty.*error|empty.*error.*loading|error.*empty.*loading/is, NONE],
  notNeeded: ["Which states does the file say are not needed? Their names, or NOT SPECIFIED.", /(?=.*partial)(?=.*permission)(?=.*signed)/is, NONE],
  offline: ["What does the screen show when the device is offline?", NONE, NONE],
  whenEmpty: ["When is the empty state shown?", /no room/i, NONE],
  timeout: ["After how long does loading count as failed?", /10 ?s/i, NONE],
  hiddenInError: ["Which layer of the normal design is hidden in the error state? Its id.", /\brooms\b/i, NONE],
  emptyAnnounced: ["What does a screen reader announce when the empty state appears?", /no rooms free on these dates/i, NONE],
  errorFocus: ["Where does focus go when the error state appears? A layer's id.", /problem-title/i, NONE],
  arrived: ["What is announced when the rooms arrive?", /2 rooms free/i, NONE],
  choose: ["What does the button of the Garden room do, and where does it go?", /booking/i, NONE],
  retry: ["What does the button that tries again do, and which state comes next?", /loading/i, NONE],
  changeDates: ["What does the button that changes the dates do?", /date picker/i, NONE],
  sticky: ["Which parts stay in place while the page scrolls?", /nothing|none|no part/i, NONE],
  pressed: ["What does a room's button look like while it is pressed?", NONE, NONE],
  bookingFails: ["What happens if the booking can't be started?", NONE, NONE],
};

const system = "You are about to build a screen of an app from its design file. Answer the questions about it only from the file. Where the file doesn't say, answer exactly NOT SPECIFIED. Never guess. Keep each answer to one sentence.";
const schema = {
  type: "object", additionalProperties: false, required: Object.keys(QUESTIONS),
  properties: Object.fromEntries(Object.entries(QUESTIONS).map(([id, [description]]) => [id, { type: "string", description }])),
};
const files = {
  proposed: join(here, "rooms.json"),
  today: join(here, "../../examples/multi-brand.screens/screens/rooms.json"),
};

const [out, runs = "3", ...named] = process.argv.slice(2);
if (!out) {
  console.error("Usage: node bench/screen-states/ask.mjs OUT_DIR [runs] [model...]");
  process.exit(1);
}
const models = named.length ? named : ["claude-haiku-5-5", "claude-sonnet-5-6"];
console.log(`Plan: ${checkPlan()}`);
if (!existsSync(out)) mkdirSync(out, { recursive: true });
const client = claudeCode({ dir: out, parallel: 3, log: () => {} });
const questions = Object.entries(QUESTIONS).map(([id, [text]]) => `- ${id}: ${text}`).join("\n");
const all = [];
for (const model of models) {
  for (const [input, path] of Object.entries(files)) {
    const requests = Array.from({ length: Number(runs) }, (_, run) => ({
      custom_id: String(run),
      params: {
        model, system,
        // The run number only keeps each run's saved reply apart.
        output_config: { effort: "low", format: { schema } }, run,
        messages: [{ role: "user", content: `${readFileSync(path, "utf8")}\n\nQuestions:\n${questions}` }],
      },
    }));
    const replies = await client.send(`${model}-${input}`, requests);
    let right = 0;
    for (const [run, { message }] of Object.entries(replies)) {
      const answers = JSON.parse(message.content[0].text);
      for (const [id, [, proposed, today]] of Object.entries(QUESTIONS)) {
        const ok = (input === "proposed" ? proposed : today).test(answers[id] ?? "");
        right += ok;
        all.push({ model, input, run, id, ok, answer: answers[id] });
        if (!ok) console.log(`  ${model} ${input} run ${run} ${id}: ${answers[id]}`);
      }
    }
    console.log(`${model} ${input}: ${right} of ${requests.length * Object.keys(QUESTIONS).length}`);
  }
}
writeFileSync(join(out, "answers.json"), JSON.stringify(all, null, 2) + "\n");
