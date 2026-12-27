// Design tasks in the words a person would use, and the project each starts
// from. None names a tool or a file format: finding those is part of the task.

import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const examples = fileURLToPath(new URL("../../examples", import.meta.url));
const read = (file) => JSON.parse(readFileSync(file, "utf8"));
const write = (file, doc) => writeFileSync(file, `${JSON.stringify(doc, null, 2)}\n`);

function* layers(nodes) {
  for (const n of nodes ?? []) {
    yield n;
    yield* layers(n.children);
  }
}

/** Three accessibility problems to find: no heading, a file name as a label, and a vague button. */
function plantProblems(project) {
  const file = join(project, "screens/booking.json");
  const screen = read(file);
  const by = Object.fromEntries([...layers(screen.children)].map((n) => [n.id, n]));
  delete by.title.a11y;
  by.logo.a11y = { ...by.logo.a11y, label: "logo-final.png" };
  by.change.props.label = "Click here";
  write(file, screen);
}

/** A component nothing uses, and a button on Home that goes to What's new. */
function addUnused(project) {
  write(join(project, "components/badge.json"), { ...read(join(project, "components/button.json")), id: "badge", name: "Badge" });
  const file = join(project, "screens/home.json");
  const home = read(file);
  const button = [...layers(home.children)].find((n) => n.type === "instance" && n.component === "button");
  home.behavior = { ...home.behavior, layers: { ...home.behavior?.layers, [button.id]: { goesTo: "whats-new" } } };
  write(file, home);
}

/**
 * `from` is the example to start with, `prepare` changes it first, and `writes`
 * lets the agent write code beside the design.
 */
export const TASKS = {
  signin: { from: "starter", prompt: "Design a sign-in screen for this app, with email and password, a way to reset a forgotten password, and a way to create an account instead. It has to work on phones, tablets and desktop." },
  states: { from: "starter", prompt: "The settings screen gets its values from our server. Design what people see while they load and when they can't be loaded, so a developer can build it." },
  desktop: { from: "multi-brand", prompt: "On desktop, put the booking details on the left and the two buttons on the right, one above the other, on the Booking screen. Leave phone and tablet the way they are." },
  banner: { from: "multi-brand", prompt: "Add a green \"Your booking is confirmed\" banner at the top of the Booking screen, above the heading. It has to look right in light and dark, for both brands." },
  review: { from: "multi-brand", prepare: plantProblems, prompt: "Review the Booking screen for accessibility and fix what you find." },
  code: { from: "multi-brand", writes: true, prompt: "Build the Rooms screen in React with TypeScript and plain CSS. Put it in src/Rooms.tsx and src/Rooms.css. A function `fetchRooms(): Promise<Room[]>` and the type `Room` are exported from src/api.ts, and `navigate(path)` from src/router.ts." },
  toggle: { from: "starter", prompt: "On the Settings screen, Notifications should be an on/off switch instead of text. Make it something we can reuse for other settings." },
  explore: { from: "starter", prompt: "Try two different ideas for the Home screen's layout that we can compare. Don't change the real one yet." },
  german: { from: "multi-brand", prompt: "We're launching in Germany. Make the Booking screen available in German." },
  vague: { from: "starter", prompt: "Make this bigger." },
  drop: { from: "starter", prepare: addUnused, prompt: "We're dropping the What's new screen, and we don't need the Badge component any more. Take both out of the design." },
  recolor: { from: "starter", prompt: "Our brand blue is changing to a deep green. Change it everywhere, in light and dark." },
  tidy: { from: "starter", prepare: addUnused, prompt: "Tidy up this design project." },
};

/** Makes the folder an agent works in, with its project committed to git. Returns the project's path. */
export function setUp(task, app, bin) {
  const project = join(app, "design.screens");
  mkdirSync(app, { recursive: true });
  cpSync(join(examples, `${task.from}.screens`), project, { recursive: true });
  if (task.prepare) {
    task.prepare(project);
    execFileSync(bin, ["-C", project, "fmt"]);
  }
  const git = (...args) => execFileSync("git", ["-C", app, "-c", "user.name=bench", "-c", "user.email=bench@example.com", "-c", "commit.gpgsign=false", ...args]);
  git("init", "-q");
  git("add", ".");
  git("commit", "-qm", "Start");
  return project;
}
