// Turns the proposed `states` of a screen into screens that Screens can already
// draw and check: one screen for each state, in a copy of the multi-brand example.
//
//   node bench/screen-states/apply.mjs OUT.screens
//   cargo run -q -p screens-cli -- -C OUT.screens validate
//
// A prototype for docs/decisions/screen-states.md, not the implementation.

import { cpSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

/** Merges overrides as breakpoints do: objects merge, `null` removes a field. */
export function merge(target, fields) {
  for (const [key, value] of Object.entries(fields)) {
    if (value === null) delete target[key];
    else if (isObject(value) && isObject(target[key])) merge(target[key], value);
    else target[key] = structuredClone(value);
  }
}

/** Takes out of `target` every field that `fields` sets. */
export function drop(target, fields) {
  for (const [key, value] of Object.entries(fields)) {
    if (isObject(value) && isObject(target[key])) drop(target[key], value);
    else delete target[key];
  }
}

export function find(nodes, id) {
  for (const node of nodes ?? []) {
    const found = node.id === id ? node : find(node.children, id);
    if (found) return found;
  }
}

/** The screen in one state, or its base design, in today's format. */
export function inState(source, name) {
  const { states = {}, behavior, ...screen } = structuredClone(source);
  if (!name) return screen;
  for (const [id, fields] of Object.entries(states[name].overrides ?? {})) {
    const node = find(screen.children, id);
    if (!node) throw new Error(`state ${name} overrides unknown layer ${id}`);
    merge(node, fields);
    // The state wins over every breakpoint.
    for (const bp of Object.values(screen.breakpoints ?? {})) {
      if (bp.overrides?.[id]) drop(bp.overrides[id], fields);
    }
  }
  return { ...screen, id: `${screen.id}-${name}`, name: `${screen.name}, ${name}` };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const out = process.argv[2];
  if (!out || existsSync(out)) {
    console.error("Usage: node bench/screen-states/apply.mjs OUT.screens (a folder that doesn't exist yet)");
    process.exit(1);
  }
  const screen = JSON.parse(readFileSync(join(here, "rooms.json"), "utf8"));
  cpSync(join(here, "../../examples/multi-brand.screens"), out, { recursive: true });
  const drawn = Object.keys(screen.states).filter((name) => screen.states[name].overrides);
  for (const name of [null, ...drawn]) {
    const result = inState(screen, name);
    writeFileSync(join(out, "screens", `${result.id}.json`), JSON.stringify(result, null, 2) + "\n");
  }
}
