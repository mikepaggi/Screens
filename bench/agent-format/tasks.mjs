// The documents, questions and edits for the experiment in
// docs/decisions/agent-format.md. Every question has one right answer and every
// edit one right result. Both are computed from the document here, so a change
// to a document can't leave a stale answer behind.

export const clone = (v) => structuredClone(v);
const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

/** Every layer, in document order, as [layer, parent]. */
export function layers(doc) {
  const walk = (list, parent) => list.flatMap((n) => [[n, parent], ...walk(n.children ?? [], n)]);
  return walk(doc.children, null);
}

export const find = (doc, id) => {
  const hit = layers(doc).find(([n]) => n.id === id);
  if (!hit) throw new Error(`no layer ${id}`);
  return hit[0];
};

const siblings = (doc, id) => {
  const hit = layers(doc).find(([n]) => n.id === id);
  if (!hit) throw new Error(`no layer ${id}`);
  return hit[1]?.children ?? doc.children;
};

function merge(into, from) {
  for (const [k, v] of Object.entries(from)) {
    if (v === null) delete into[k];
    else if (isObject(v) && isObject(into[k])) merge(into[k], v);
    else into[k] = clone(v);
  }
}

// The breakpoints of the starter's design system, narrowest first.
const ORDER = ["md", "lg"];

/** The document as it is at `breakpoint`: mobile-first, so lg includes md. */
export function at(doc, breakpoint) {
  const out = clone(doc);
  for (const name of ORDER.slice(0, ORDER.indexOf(breakpoint) + 1)) {
    const overrides = doc.breakpoints?.[name]?.overrides ?? {};
    for (const [id, fields] of Object.entries(overrides)) merge(find(out, id), fields);
  }
  return out;
}

const ids = (doc, test) => layers(doc).filter(([n]) => test(n)).map(([n]) => n.id);

function remove(doc, id) {
  const list = siblings(doc, id);
  const gone = list.splice(list.findIndex((n) => n.id === id), 1)[0];
  return gone;
}

function insertAfter(doc, id, ...nodes) {
  const list = siblings(doc, id);
  list.splice(list.findIndex((n) => n.id === id) + 1, 0, ...nodes);
}

// ---- The large screen --------------------------------------------------------

const BODIES = [
  "Some supporting text that wraps onto a second line in a narrow card.",
  "Shared with everyone on your team, including guests.",
  "Updated a few minutes ago from the main branch.",
  "Needs a review before it can go to production.",
  "Only you can see this until you publish it.",
];

/**
 * A 200-layer screen like the ones `screens bench` generates, except that some
 * cards differ. In the generated ones all 50 cards are alike, so there is
 * nothing to ask about them, and slimmed JSON is identical to minified JSON.
 */
export function largeScreen() {
  const cards = Array.from({ length: 50 }, (_, c) => ({
    id: `card-${c}`,
    type: "frame",
    width: "fill",
    fill: c % 7 === 3 ? "{color.surface.default}" : "{color.surface.subtle}",
    radius: "{radius.md}",
    layout: {
      direction: "column",
      gap: c % 10 === 7 ? "{space.xs}" : "{space.sm}",
      padding: {
        top: c % 9 === 4 ? "{space.lg}" : "{space.md}",
        right: "{space.md}",
        bottom: "{space.md}",
        left: "{space.md}",
      },
    },
    children: [
      {
        id: `title-${c}`, type: "text", width: "fill", text: `Card ${c}`,
        style: { typography: c % 13 === 6 ? "{typography.body}" : "{typography.label}", color: "{color.text.primary}" },
      },
      {
        id: `body-${c}`, type: "text", width: "fill", text: BODIES[(c * 3 + (c % 4)) % BODIES.length],
        style: { typography: "{typography.body}", color: c % 11 === 5 ? "{color.text.primary}" : "{color.text.secondary}" },
      },
      {
        id: `action-${c}`, type: "instance", component: "button", width: "fill",
        props: { label: `Open ${c}`, variant: c % 8 === 3 ? "primary" : "secondary" },
      },
    ],
  }));
  // Out of numeric order in one place, so order can't be guessed from the ids.
  cards.splice(35, 0, ...cards.splice(29, 1));
  return {
    format: "screens/0", id: "large", name: "Large", width: 390, height: 844, fill: "{color.surface.default}",
    children: [{
      id: "page", type: "frame", width: 390, height: "hug",
      layout: { direction: "column", gap: "{space.md}", padding: "{space.lg}" },
      children: cards,
    }],
    breakpoints: {
      md: {
        height: 1024,
        overrides: {
          page: { width: 768 },
          "card-4": { layout: { direction: "row" } },
          "card-19": { layout: { direction: "row" } },
          "card-33": { layout: { direction: "row" } },
          "body-8": { style: { color: "{color.text.primary}" } },
          "body-21": { style: { color: "{color.text.primary}" } },
        },
      },
      lg: {
        width: 1280, height: 800,
        overrides: {
          page: { width: 1280 },
          "card-12": { visible: false },
          "card-40": { visible: false },
          "card-19": { layout: { direction: "column" } },
          "card-26": { layout: { direction: "row" } },
        },
      },
    },
  };
}

// ---- Reading -----------------------------------------------------------------

const isCard = (n) => /^card-/.test(n.id);
const q = (screen, id, ask, answer) => ({ kind: "read", screen, id: `${screen}-read-${id}`, ask, answer });

export const QUESTIONS = [
  q("settings", "secondary-md", "Which layers use `{color.text.secondary}` as their text color at `md`? Give their ids.",
    (d) => ids(at(d, "md"), (n) => n.style?.color === "{color.text.secondary}")),
  q("settings", "text-size-value", "What value does the Text size row show?", (d) => [find(d, "text-size").props.value]),
  q("settings", "app-rows", "Which component instances are inside the layer `app`? Give their ids.",
    (d) => find(d, "app").children.filter((n) => n.type === "instance").map((n) => n.id)),
  q("settings", "page-top-lg", "What is the top padding of `page` at `lg`? Give the token reference.",
    (d) => [find(at(d, "lg"), "page").layout.padding.top]),
  q("settings", "page-top-base", "What is the top padding of `page` in the base design? Give the token reference.",
    (d) => [find(d, "page").layout.padding.top]),
  q("settings", "sign-out-md", "How wide is `sign-out` at `md`? Give the number.", (d) => [find(at(d, "md"), "sign-out").width]),
  q("settings", "top-lg", "How wide is `top` at `lg`? Give the number.", (d) => [find(at(d, "lg"), "top").width]),
  q("settings", "a11y-hidden", "Which layers are hidden from screen readers? Give their ids.",
    (d) => ids(d, (n) => n.a11y?.hidden === true)),
  q("settings", "heading-parent", "Which layer directly contains `app-heading`? Give its id.",
    (d) => [layers(d).find(([n]) => n.id === "app-heading")[1].id]),
  q("settings", "sign-out-component", "Which component is `sign-out` an instance of?", (d) => [find(d, "sign-out").component]),
  q("settings", "app-section-gap", "What is the gap of `app-section`? Give the token reference.",
    (d) => [find(d, "app-section").layout.gap]),
  q("settings", "width-changes", "Which layers have a different width at `md` than in the base design? Give their ids.",
    (d) => { const md = at(d, "md"); return ids(d, (n) => find(md, n.id).width !== n.width); }),
  q("settings", "instance-count", "How many layers on this screen are component instances? Give the number.",
    (d) => [ids(d, (n) => n.type === "instance").length]),
  q("settings", "page-justify", "What is `justify` for `page` at `lg`?", (d) => [find(at(d, "lg"), "page").layout.justify]),
  q("settings", "headings", "Which layers have the accessibility role `heading`? Give their ids.",
    (d) => ids(d, (n) => n.a11y?.role === "heading")),

  q("large", "default-fill", "Which cards have the fill `{color.surface.default}`? Give the card ids.",
    (d) => ids(d, (n) => isCard(n) && n.fill === "{color.surface.default}")),
  q("large", "primary-actions", "Which buttons use the variant `primary`? Give their ids.",
    (d) => ids(d, (n) => n.props?.variant === "primary")),
  q("large", "body-primary-base", "Which `body-` layers use `{color.text.primary}` in the base design? Give their ids.",
    (d) => ids(d, (n) => /^body-/.test(n.id) && n.style.color === "{color.text.primary}")),
  q("large", "body-primary-md", "Which `body-` layers use `{color.text.primary}` at `md`? Give their ids.",
    (d) => ids(at(d, "md"), (n) => /^body-/.test(n.id) && n.style.color === "{color.text.primary}")),
  q("large", "row-md", "Which cards lay out their children in a row at `md`? Give the card ids.",
    (d) => ids(at(d, "md"), (n) => isCard(n) && n.layout.direction === "row")),
  q("large", "row-lg", "Which cards lay out their children in a row at `lg`? Give the card ids.",
    (d) => ids(at(d, "lg"), (n) => isCard(n) && n.layout.direction === "row")),
  q("large", "title-body-type", "Which `title-` layers use `{typography.body}`? Give their ids.",
    (d) => ids(d, (n) => /^title-/.test(n.id) && n.style.typography === "{typography.body}")),
  q("large", "tight-gap", "Which cards have the gap `{space.xs}`? Give the card ids.",
    (d) => ids(d, (n) => isCard(n) && n.layout.gap === "{space.xs}")),
  q("large", "action-label", "What is the label of `action-37`?", (d) => [find(d, "action-37").props.label]),
  q("large", "top-padding", "Which cards have the top padding `{space.lg}`? Give the card ids.",
    (d) => ids(d, (n) => isCard(n) && n.layout.padding.top === "{space.lg}")),
  q("large", "card-count", "How many cards does `page` contain? Give the number.", (d) => [find(d, "page").children.length]),
  q("large", "hidden-lg", "Which layers are hidden at `lg`? Give their ids.", (d) => ids(at(d, "lg"), (n) => n.visible === false)),
  q("large", "after-28", "Which card comes directly after `card-28`? Give its id.",
    (d) => { const all = find(d, "page").children; return [all[all.findIndex((n) => n.id === "card-28") + 1].id]; }),
  q("large", "body-text", `Which layers have the text "${BODIES[3]}"? Give their ids.`, (d) => ids(d, (n) => n.text === BODIES[3])),
  q("large", "fill-and-variant", "Which cards have the fill `{color.surface.default}` and also contain a `primary` button? Give the card ids.",
    (d) => ids(d, (n) => isCard(n) && n.fill === "{color.surface.default}" && n.children.some((x) => x.props?.variant === "primary"))),
];

// ---- Editing -----------------------------------------------------------------

const e = (screen, id, ask, apply) => ({ kind: "edit", screen, id: `${screen}-edit-${id}`, ask, apply });

const divider = (id) => ({
  id, type: "rect", width: "fill", height: "{size.divider}", fill: "{color.divider}", a11y: { hidden: true },
});

export const EDITS = [
  e("settings", "value", "Make the Appearance row show the value `Dark`.", (d) => { find(d, "appearance").props.value = "Dark"; }),
  e("settings", "add-row",
    "Add a row directly after Appearance: id `language`, label `Language`, value `English`, otherwise like the other rows. Put a divider with the id `divider-app-3` between Appearance and the new row, like the other dividers. The divider that already follows Appearance then follows the new row.",
    (d) => insertAfter(d, "appearance", divider("divider-app-3"), {
      id: "language", type: "instance", width: "fill", component: "list-row", props: { label: "Language", value: "English" },
    })),
  e("settings", "remove-row", "Remove the Plan row and the divider above it.",
    (d) => { remove(d, "plan"); remove(d, "divider-account-1"); }),
  e("settings", "width-lg", "Make `sign-out` 600 wide at `lg`. Change nothing at other sizes.",
    (d) => { d.breakpoints.lg.overrides["sign-out"].width = 600; }),
  e("settings", "padding-base", "Set the top padding of `page` to `{space.xl}` in the base design. Leave the breakpoints as they are.",
    (d) => { find(d, "page").layout.padding.top = "{space.xl}"; }),
  e("settings", "gap", "Set the gap of `app-section` to `{space.md}`.", (d) => { find(d, "app-section").layout.gap = "{space.md}"; }),
  e("settings", "rename", "Rename the layer `app-section` to `App preferences`. Only its name changes, not its id or any text.",
    (d) => { find(d, "app-section").name = "App preferences"; }),
  e("settings", "swap", "Swap the Notifications and Text size rows. The dividers stay where they are.",
    (d) => {
      const list = find(d, "app").children;
      const [a, b] = ["notifications", "text-size"].map((id) => list.findIndex((n) => n.id === id));
      [list[a], list[b]] = [list[b], list[a]];
    }),
  e("settings", "radius", "Set the corner radius of the layer `account` to `{radius.sm}`.",
    (d) => { find(d, "account").radius = "{radius.sm}"; }),
  e("settings", "new-override", "At `md`, set the gap of `account-section` to `{space.md}`. The base design stays as it is.",
    (d) => { d.breakpoints.md.overrides["account-section"] = { layout: { gap: "{space.md}" } }; }),

  e("large", "text", "Change the text of `body-23` to `Ready to share.`", (d) => { find(d, "body-23").text = "Ready to share."; }),
  e("large", "variants", "Change every button that uses the variant `primary` to `secondary`.",
    (d) => { for (const [n] of layers(d)) if (n.props?.variant === "primary") n.props.variant = "secondary"; }),
  e("large", "delete", "Delete `card-33` and everything in it, and its override at `md`.",
    (d) => { remove(d, "card-33"); delete d.breakpoints.md.overrides["card-33"]; }),
  e("large", "insert",
    "Add a copy of `card-17` directly after it. In the copy, use 50 in place of 17 in every id, in the title and in the button label.",
    (d) => {
      const copy = clone(find(d, "card-17"));
      copy.id = "card-50";
      const [title, body, action] = copy.children;
      Object.assign(title, { id: "title-50", text: "Card 50" });
      body.id = "body-50";
      action.id = "action-50";
      action.props.label = "Open 50";
      insertAfter(d, "card-17", copy);
    }),
  e("large", "fill", "Set the fill of `card-9` to `{color.surface.default}`.", (d) => { find(d, "card-9").fill = "{color.surface.default}"; }),
  e("large", "move", "Move `card-5` to the end of `page`, after every other card.",
    (d) => { find(d, "page").children.push(remove(d, "card-5")); }),
  e("large", "row-md", "At `md`, make `card-20` lay out its children in a row. The base design stays as it is.",
    (d) => { d.breakpoints.md.overrides["card-20"] = { layout: { direction: "row" } }; }),
  e("large", "unhide", "Show `card-12` at `lg` again by removing its override there.",
    (d) => { delete d.breakpoints.lg.overrides["card-12"]; }),
  e("large", "typography", "Set the typography of `title-40` to `{typography.body}`.",
    (d) => { find(d, "title-40").style.typography = "{typography.body}"; }),
  e("large", "padding", "Set the bottom padding of `card-44` to `{space.lg}`. The other sides stay as they are.",
    (d) => { find(d, "card-44").layout.padding.bottom = "{space.lg}"; }),
];

export const TASKS = [...QUESTIONS, ...EDITS];
