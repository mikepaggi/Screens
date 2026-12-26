// Turns the proposed `states` of components into components that Screens can
// already draw and check: one for each state and pair of states, in a copy of the
// multi-brand example, with a screen that shows them all.
//
//   node bench/screen-states/components.mjs OUT.screens
//   cargo run -q -p screens-cli -- -C OUT.screens validate
//
// A prototype for docs/decisions/screen-states.md, not the implementation.

import { cpSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { drop, find, merge } from "./apply.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const read = (path) => JSON.parse(readFileSync(path, "utf8"));
const write = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + "\n");

/** Merges, but keeps `null`, as a variant has to remove what its state set. */
function lay(target, fields) {
  for (const [key, value] of Object.entries(fields)) {
    if (value && typeof value === "object" && typeof target[key] === "object" && target[key]) lay(target[key], value);
    else target[key] = structuredClone(value);
  }
}

/** Later ones win, whatever order an instance lists them in. Focus is last, so
 *  that nothing can hide it. */
const ORDER = ["hover", "pressed", "selected", "invalid", "disabled", "focus"];
/** What a control that can't be used doesn't show. */
const NOT_DISABLED = ["hover", "pressed", "invalid"];
const last = (name) => (ORDER.includes(name) ? ORDER.indexOf(name) : -1);

/** The entries of `states` that apply when `names` are on, in order: each state,
 *  then each combination of them, such as `invalid+focus`. */
export function applied(states, names) {
  const disabled = names.includes("disabled");
  const single = names.filter((n) => states[n] && !(disabled && NOT_DISABLED.includes(n)));
  const combined = Object.keys(states).filter((key) => key.includes("+") && key.split("+").every((n) => names.includes(n)));
  const places = (key) => key.split("+").map(last).sort((a, b) => a - b);
  const compare = (a, b) => a.length - b.length || a.map((x, i) => x - b[i]).find((d) => d) || 0;
  return [...single, ...combined].sort((a, b) => compare(places(a), places(b)));
}

/** The component with some states on, in today's format. */
export function withStates(source, names) {
  const { states = {}, code, ...component } = structuredClone(source);
  for (const name of applied(states, names)) {
    const { overrides = {}, variants = {} } = states[name];
    for (const [id, fields] of Object.entries(overrides)) {
      merge(find([component.root], id), fields);
      // The state wins over every variant.
      for (const byValue of Object.values(component.variants ?? {})) {
        for (const nodes of Object.values(byValue)) if (nodes[id]) drop(nodes[id], fields);
      }
    }
    for (const [prop, byValue] of Object.entries(variants)) {
      for (const [value, nodes] of Object.entries(byValue)) {
        const target = (((component.variants ??= {})[prop] ??= {})[value] ??= {});
        for (const [id, fields] of Object.entries(nodes)) lay((target[id] ??= {}), fields);
      }
    }
  }
  return names.length ? { ...component, id: [component.id, ...names].join("--") } : component;
}

/** Tokens the example has no need for until it has states. */
function addTokens(out) {
  const base = read(join(out, "tokens/base.tokens.json"));
  const alias = (to) => ({ $value: `{color.neutral.${to}}` });
  const color = (hex) => ({ $value: { colorSpace: "srgb", components: [1, 3, 5].map((i) => +(parseInt(hex.slice(i, i + 2), 16) / 255).toFixed(4)), hex } });
  Object.assign(base.color.border, { control: alias(600), focus: alias(900), invalid: color("#b3261e") });
  // The error icon is filled with the color of the outline.
  base.color.border.invalid.$extensions = { "io.github.mikepaggi.screens.scopes": ["fill", "stroke"] };
  base.color.text.primary.$extensions = { "io.github.mikepaggi.screens.scopes": ["text", "stroke"] };
  base.color.text.disabled = alias(400);
  base.border.width.focus = { $value: { value: 3, unit: "px" } };
  write(join(out, "tokens/base.tokens.json"), base);
  const dark = read(join(out, "tokens/color-mode/dark.tokens.json"));
  Object.assign(dark.color.border, { control: alias(400), focus: alias(50), invalid: color("#ffb4ab") });
  dark.color.text.disabled = alias(600);
  write(join(out, "tokens/color-mode/dark.tokens.json"), dark);
}

const out = process.argv[2];
if (!out || existsSync(out)) {
  console.error("Usage: node bench/screen-states/components.mjs OUT.screens (a folder that doesn't exist yet)");
  process.exit(1);
}
cpSync(join(here, "../../examples/multi-brand.screens"), out, { recursive: true });
addTokens(out);

const text = (id, value, style, a11y) => ({
  id, type: "text", width: "fill", text: value,
  style: { typography: `{typography.${style}}`, color: "{color.text.primary}" }, ...(a11y && { a11y }),
});
const column = (id, children, more = {}) => ({ id, type: "frame", width: "fill", layout: { direction: "column", gap: "{space.md}" }, ...more, children });
const columns = [];
for (const [file, looks] of [
  ["button", [["Primary", { variant: "primary" }], ["Secondary", { variant: "secondary" }]]],
  ["text-field", [["Text field", {}]]],
]) {
  const source = read(join(here, "components", `${file}.json`));
  const names = Object.keys(source.states).filter((name) => !name.includes("+"));
  const pairs = names.flatMap((a, i) => names.slice(i + 1).map((b) => [a, b]));
  const sets = [[], ...names.map((n) => [n]), ...pairs];
  for (const set of sets) {
    const component = withStates(source, set);
    write(join(out, "components", `${component.id}.json`), component);
  }
  for (const [title, props] of looks) {
    const id = title.toLowerCase().replace(" ", "-");
    columns.push(column(`${id}-column`, [
      text(`${id}-title`, title, "label", { role: "heading", level: 2 }),
      ...sets.map((set) => {
        const name = set.join(" + ") || "normal";
        const content = file === "button" ? { label: `Save, ${name}` } : { label: `Email, ${name}`, value: "sam@example", help: "We send your booking here.", error: "Add the end of the address, such as .com" };
        return { id: [id, ...set].join("-"), type: "instance", component: [file, ...set].join("--"), width: "fill", props: { ...content, ...props } };
      }),
    ]));
  }
}
write(join(out, "screens/component-states.json"), {
  format: "screens/0", id: "component-states", name: "Component states", width: 1000, height: 1400, fill: "{color.surface.default}",
  children: [{
    id: "page", type: "frame", width: 1000, height: 1400, layout: { direction: "column", gap: "{space.lg}", padding: "{space.xl}" },
    children: [text("title", "Component states", "title", { role: "heading", level: 1 }), { id: "columns", type: "frame", width: "fill", layout: { direction: "row", gap: "{space.xl}" }, children: columns }],
  }],
});
