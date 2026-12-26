// Asks a fresh agent about a screen's states and behavior, given only its file.
// Runs on the claude.ai plan that Claude Code is signed in with.
//
//   node bench/screen-states/ask.mjs OUT_DIR [runs] [model...]
//   node bench/screen-states/ask.mjs --components OUT_DIR [runs] [model...]
//
// `proposed` is rooms.json with states and behavior; `today` is the same screen
// as the multi-brand example had it before them. Neither comes with an explanation of the
// format. `--components` asks about the button and the text field instead. Replies are saved in OUT_DIR, so the grading can be read and repeated.

import { execFileSync } from "node:child_process";
import { mkdirSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { checkPlan, claudeCode } from "../agent-format/claude-code.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const NONE = /not specified|(does not|doesn't) say/i;

/** Each question, and what a right answer has: for the proposal, then for today. */
const SCREEN = {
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

const COMPONENTS = {
  buttonStates: ["Which states of the button have a design? Their names.", /(?=.*hover)(?=.*pressed)(?=.*focus)(?=.*disabled)/is],
  secondaryHover: ["What is the fill of a secondary button while the pointer is over it? A token.", /surface\.subtle/i],
  primaryHover: ["What is the fill of a primary button while the pointer is over it? A token.", /accent\.pressed/i],
  secondaryPressed: ["How see-through is a secondary button while pressed? Its opacity, or NONE if it isn't.", /none|not see|fully opaque|\b1(\.0)?\b|100/i],
  focusLook: ["What changes on a button when it has focus?", /stroke|border|outline/i],
  whyDisabled: ["What should be near a disabled button?", /why|reason|explain/i],
  invalidWhen: ["When is the text field checked?", /leav|blur/i],
  invalidShows: ["In an invalid text field, what is shown in place of the help text?", /error/i],
  invalidAnnounced: ["What does a screen reader announce when the text field becomes invalid?", /error/i],
  invalidCode: ["Which prop makes the React text field invalid?", /isInvalid/],
  hoverCode: ["Which prop makes the React button look hovered?", NONE],
  busy: ["What does the button look like while its action is running?", NONE],
  empty: ["What does the text field show before anything is typed?", NONE],
  both: ["If a text field is invalid and has focus, which outline color wins?", NONE],
};

const system = "You are about to build part of an app from its design files. Answer the questions about it only from the file. Where the file doesn't say, answer exactly NOT SPECIFIED. Never guess. Keep each answer to one sentence.";
const files = {
  proposed: [join(here, "rooms.json")],
  today: [],
};

// The example has the states now, so `today` is from the commit before them.
const before = "1956240:examples/multi-brand.screens/screens/rooms.json";
const text = (input, paths) => input === "today"
  ? execFileSync("git", ["show", before], { cwd: here, encoding: "utf8" })
  : paths.map((p) => readFileSync(p, "utf8")).join("\n\n");

const args = process.argv.slice(2);
const components = args[0] === "--components" && Boolean(args.shift());
const QUESTIONS = components ? COMPONENTS : SCREEN;
const inputs = components ? { components: ["button", "text-field"].map((f) => join(here, "components", `${f}.json`)) } : files;
const schema = {
  type: "object", additionalProperties: false, required: Object.keys(QUESTIONS),
  properties: Object.fromEntries(Object.entries(QUESTIONS).map(([id, [description]]) => [id, { type: "string", description }])),
};
const [out, runs = "3", ...named] = args;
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
  for (const [input, paths] of Object.entries(inputs)) {
    const requests = Array.from({ length: Number(runs) }, (_, run) => ({
      custom_id: String(run),
      params: {
        model, system,
        // The run number only keeps each run's saved reply apart.
        output_config: { effort: "low", format: { schema } }, run,
        messages: [{ role: "user", content: `${text(input, paths)}\n\nQuestions:\n${questions}` }],
      },
    }));
    const replies = await client.send(`${model}-${input}`, requests);
    let right = 0;
    for (const [run, { message }] of Object.entries(replies)) {
      const answers = JSON.parse(message.content[0].text);
      for (const [id, [, proposed, today]] of Object.entries(QUESTIONS)) {
        const ok = (input === "today" ? today : proposed).test(answers[id] ?? "");
        right += ok;
        all.push({ model, input, run, id, ok, answer: answers[id] });
        if (!ok) console.log(`  ${model} ${input} run ${run} ${id}: ${answers[id]}`);
      }
    }
    console.log(`${model} ${input}: ${right} of ${requests.length * Object.keys(QUESTIONS).length}`);
  }
}
writeFileSync(join(out, "answers.json"), JSON.stringify(all, null, 2) + "\n");
