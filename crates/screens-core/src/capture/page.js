// Reads the page it runs in, for `screens_core::capture` to turn into a screen.
//
// The body of an async function: it returns the capture as JSON text. It says what
// the browser worked out, and leaves what that means to the core. It only reads,
// apart from scrolling through the page so that what loads late is there.
//
// Layers are a flat list, each with the index of the one around it, so that a page
// with deep nesting needs no deep JSON.
const MAX_LAYERS = 6000;
const MAX_IMAGE_BYTES = 8 * 1024 * 1024;
const MAX_IMAGES_BYTES = 32 * 1024 * 1024;

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const root = document.documentElement;
const round = (n) => Math.round(n * 100) / 100;

// MARK: Waiting for the page

async function settle() {
  const until = performance.now() + 6000;
  let changed = performance.now();
  const watcher = new MutationObserver(() => { changed = performance.now(); });
  watcher.observe(root, { childList: true, subtree: true, characterData: true });
  while (performance.now() < until && (document.readyState !== "complete" || performance.now() - changed < 400)) await sleep(50);
  // A busy page would keep this going to its end twice.
  const height = Math.min(root.scrollHeight, 30 * innerHeight);
  const [left, top] = [scrollX, scrollY];
  for (let y = 0; y < height; y += innerHeight) {
    scrollTo({ left: 0, top: y, behavior: "instant" });
    await sleep(40);
  }
  scrollTo({ left: 0, top: 0, behavior: "instant" });
  // A lazy one that is hidden never loads.
  const waits = [...document.images].filter((i) => !i.complete && i.getClientRects().length)
    .map((i) => new Promise((done) => { i.addEventListener("load", done); i.addEventListener("error", done); }));
  if (document.fonts) waits.push(document.fonts.ready);
  await Promise.race([Promise.all(waits), sleep(3000)]);
  await sleep(100);
  watcher.disconnect();
  return () => scrollTo({ left, top, behavior: "instant" });
}

// MARK: Which CSS variables a value came from

// The properties a token can be linked for, with the shorthands that set them.
const box4 = (name, end = "") => ["top", "right", "bottom", "left"].map((s) => `${name}-${s}${end}`);
const LINKED = {
  color: ["color"],
  background: ["background-color", "background"],
  border: ["border", "border-color", ...box4("border"), ...box4("border", "-color")],
  radius: ["border-radius", "border-top-left-radius"],
  gap: ["gap", "row-gap", "column-gap", "grid-gap"],
  padding: ["padding", "padding-inline", "padding-block", ...box4("padding"), "padding-inline-start", "padding-block-start"],
  fontSize: ["font-size", "font"],
};
const linkedRules = [];

function readRules(rules) {
  for (const rule of rules) {
    if (rule instanceof CSSStyleRule) {
      const uses = usesOf(rule.style);
      if (uses) linkedRules.push([rule.selectorText, uses]);
    } else if (rule instanceof CSSMediaRule) {
      if (matchMedia(rule.conditionText).matches) readRules(rule.cssRules);
    } else if (rule instanceof CSSImportRule) {
      if (rule.styleSheet) readSheet(rule.styleSheet);
    } else if (rule.cssRules && !(rule instanceof CSSKeyframesRule)) {
      readRules(rule.cssRules);
    }
  }
}

function readSheet(sheet) {
  try {
    if (!sheet.disabled && (!sheet.media.mediaText || matchMedia(sheet.media.mediaText).matches)) readRules(sheet.cssRules);
  } catch {
    // Another site's stylesheet can't be read. Its colors stay unnamed.
  }
}

function usesOf(style) {
  let uses = null;
  for (const [field, properties] of Object.entries(LINKED)) {
    for (const property of properties) {
      const names = [...style.getPropertyValue(property).matchAll(/var\(\s*--([^\s,)]+)/g)].map((m) => m[1]);
      if (names.length) ((uses ??= {})[field] ??= []).push(...names);
    }
  }
  return uses;
}

function linksOf(el) {
  const found = {};
  const add = (uses) => {
    for (const [field, names] of Object.entries(uses)) (found[field] ??= new Set()).add(names.join(" "));
  };
  for (const [selector, uses] of linkedRules) {
    try { if (el.matches(selector)) add(uses); } catch { /* A selector this browser can't read. */ }
  }
  const own = usesOf(el.style);
  if (own) add(own);
  return Object.fromEntries(Object.entries(found).map(([field, names]) => [field, [...new Set([...names].join(" ").split(" "))]]));
}

const linkCache = new Map();
function links(el) {
  if (!linkCache.has(el)) linkCache.set(el, linkedRules.length || el.getAttribute("style") ? linksOf(el) : {});
  return linkCache.get(el);
}

// Color and font size are inherited, so the rule can be for an element around it.
function inheritedLinks(el) {
  const out = {};
  for (const field of ["color", "fontSize"]) {
    for (let at = el; at; at = around(at)) {
      if (links(at)[field]) { out[field] = links(at)[field]; break; }
      // Its value is another one, so what is further out didn't set it.
      const property = field === "color" ? "color" : "fontSize";
      if (around(at) && getComputedStyle(around(at))[property] !== getComputedStyle(at)[property]) break;
    }
  }
  return out;
}

// MARK: What an element is

const INTERACTIVE = "button,a[href],input,select,textarea,summary,[role=button],[role=link],[role=checkbox],[role=switch],[role=radio],[role=tab],[role=slider],[role=textbox],[role=combobox],[role=menuitem]";
const FIELD_NAMES = "input,select,textarea,[role=textbox],[role=combobox]";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();

// What is drawn in an element: a web component's own nodes, with those put in
// its slots, and only the summary of `details` that are closed.
function inner(el) {
  const nodes = [...(el.shadowRoot ?? el).childNodes].flatMap((n) => (n.tagName === "SLOT" ? n.assignedNodes({ flatten: true }) : [n]));
  if (!el.matches("details:not([open])")) return nodes;
  return nodes.filter((n) => n === el.querySelector(":scope > summary"));
}
const around = (node) => node.parentElement ?? node.parentNode?.host;

function isShown(el, style) {
  return style.display !== "none" && style.visibility === "visible" && Number(style.opacity) > 0 && el.getClientRects().length > 0;
}

// Text that only screen readers get, by the usual ways of hiding it.
function isOnlyRead(style, rect) {
  return style.position === "absolute" && ((rect.width <= 1 && rect.height <= 1) || /inset\(50%|inset\(100%|rect\((0|1)px/.test(`${style.clipPath} ${style.clip}`));
}

function nameOf(el) {
  const byId = words((el.getAttribute("aria-labelledby") ?? "").split(/\s+/).map((id) => id && document.getElementById(id)?.textContent).join(" "));
  if (byId) return byId;
  const own = words(el.getAttribute("aria-label"));
  if (own) return own;
  if (el.matches("img,area,input[type=image]")) return words(el.getAttribute("alt")) || words(el.title);
  if (el instanceof SVGElement) return words(el.querySelector(":scope > title")?.textContent);
  if (el.matches(FIELD_NAMES) || el.matches("input")) {
    const label = words([...(el.labels ?? [])].map((l) => l.innerText || l.textContent).join(" "));
    const button = el.matches("input[type=submit],input[type=button],input[type=reset]") ? words(el.value) : "";
    return label || button || words(el.title) || words(el.getAttribute("placeholder"));
  }
  if (el.matches(INTERACTIVE)) {
    // What is drawn is read from the layers. This is for what isn't drawn.
    const seen = words(el.innerText);
    if (seen && ![...el.querySelectorAll("*")].some((c) => isOnlyRead(getComputedStyle(c), c.getBoundingClientRect()))) return "";
    const pictures = [...el.querySelectorAll("img[alt],svg,[aria-label]")].map(nameOf).join(" ");
    return words(el.textContent) || words(pictures) || words(el.title);
  }
  return "";
}

// MARK: Text

const hasWords = (node) => Boolean(words(node.textContent)) || (node.nodeType === Node.ELEMENT_NODE && inner(node).some(hasWords));
const isInline = (style) => style.display === "inline" || style.display === "contents";
const isPicture = (el) => el.matches("img,svg,video,canvas,iframe,object,embed,picture,input,select,textarea,button,meter,progress,audio");

// Whether an element only has words, with inline elements around some of them.
function isWords(el) {
  for (const child of inner(el)) {
    if (child.nodeType === Node.TEXT_NODE || child.nodeType === Node.COMMENT_NODE) continue;
    if (child.nodeType !== Node.ELEMENT_NODE) return false;
    if (child.tagName === "BR" || child.tagName === "WBR") continue;
    const style = getComputedStyle(child);
    if (style.display === "none") continue;
    if (isPicture(child) || !isInline(style) || !isWords(child)) return false;
  }
  return true;
}

const lookOf = (style) => ({
  color: style.color,
  family: style.fontFamily,
  size: parseFloat(style.fontSize),
  weight: Number(style.fontWeight) || 400,
  italic: style.fontStyle !== "normal",
});

function cased(text, transform) {
  if (transform === "uppercase") return text.toLocaleUpperCase(root.lang || undefined);
  if (transform === "lowercase") return text.toLocaleLowerCase(root.lang || undefined);
  if (transform === "capitalize") return text.replace(/(^|[\s(\-“"'])(\p{L})/gu, (_, a, b) => a + b.toLocaleUpperCase(root.lang || undefined));
  return text;
}

// Tells one link from the next. Where it goes stays out, as an address can have
// something private in it.
const linkNumbers = new Map();
function linkNumber(el) {
  if (!linkNumbers.has(el)) linkNumbers.set(el, linkNumbers.size + 1);
  return linkNumbers.get(el);
}

// The words in some nodes, in runs that look the same.
function runsOf(nodes) {
  const runs = [];
  const visit = (node, link, underline) => {
    if (node.nodeType === Node.TEXT_NODE) {
      const el = around(node), style = getComputedStyle(el);
      if (style.visibility !== "visible") return;
      let text = node.data.replace(/\u00ad|\u200b/g, "");
      if (/^(pre|pre-wrap|break-spaces)$/.test(style.whiteSpace)) text = text.replace(/\t/g, "    ");
      else if (style.whiteSpace === "pre-line") text = text.replace(/[ \t]*\n[ \t]*/g, "\n").replace(/[ \t]+/g, " ");
      else text = text.replace(/[ \t\r\n\f]+/g, " ");
      if (!text) return;
      const background = getComputedStyle(el).backgroundColor;
      runs.push({
        text: cased(text, style.textTransform), ...lookOf(style), underline, link: link ? linkNumber(link) : undefined,
        links: inheritedLinks(el), lost: [
          ...(isInline(style) && !/, 0\)$|^transparent$|\/ 0\)$/.test(background) ? ["wordBackground"] : []),
          ...(style.letterSpacing !== "normal" && parseFloat(style.letterSpacing) !== 0 ? ["letterSpacing"] : []),
          ...(style.textShadow !== "none" ? ["textShadow"] : []),
          ...(style.textDecorationLine.includes("line-through") ? ["strike"] : []),
        ],
      });
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    if (node.tagName === "BR") { runs.push({ br: true }); return; }
    const style = getComputedStyle(node);
    if (style.display === "none" || isOnlyRead(style, node.getBoundingClientRect())) return;
    const inside = node.matches("a[href],[role=link]") ? node : link;
    for (const child of inner(node)) visit(child, inside, underline || style.textDecorationLine.includes("underline"));
  };
  for (const node of nodes) visit(node, null, underlinedAround(node));
  // One space between runs, and none at the ends or beside a line break.
  const out = [];
  let atStart = true;
  for (const run of runs) {
    if (run.br) {
      const last = out.at(-1);
      if (last) { last.text = last.text.replace(/ $/, "") + "\n"; atStart = true; }
      continue;
    }
    if (atStart) run.text = run.text.replace(/^ +/, "");
    if (!run.text) continue;
    atStart = /\s$/.test(run.text);
    out.push(run);
  }
  for (let last = out.at(-1); last; last = out.at(-1)) {
    last.text = last.text.replace(/\s+$/, "");
    if (last.text) break;
    out.pop();
  }
  return out;
}

function underlinedAround(node) {
  for (let el = around(node); el && el !== document.body; el = around(el)) {
    const style = getComputedStyle(el);
    if (style.textDecorationLine.includes("underline")) return true;
    if (!isInline(style)) return false;
  }
  return false;
}

// Where the words are, and on how many lines.
function inkOf(nodes) {
  const range = document.createRange();
  range.setStartBefore(nodes[0]);
  range.setEndAfter(nodes.at(-1));
  const rects = [...range.getClientRects()].filter((r) => r.width > 0 && r.height > 0);
  if (!rects.length) return null;
  const lines = [];
  for (const r of rects) {
    const middle = (r.top + r.bottom) / 2;
    if (!lines.some((l) => middle > l.top && middle < l.bottom)) lines.push(r);
  }
  const left = Math.min(...rects.map((r) => r.left)), right = Math.max(...rects.map((r) => r.right));
  const top = Math.min(...rects.map((r) => r.top)), bottom = Math.max(...rects.map((r) => r.bottom));
  return { x: left, y: top, w: right - left, h: bottom - top, lines: lines.length };
}

// MARK: Layers

const layers = [];
const images = {};
const lost = {};
const missing = [];
let cut = false;
const place = (r) => [round(r.x + scrollX), round(r.y + scrollY), round(r.w ?? r.width), round(r.h ?? r.height)];
const say = (kind) => { lost[kind] = (lost[kind] ?? 0) + 1; };

// The element of each layer, and where each node is in the one around it.
const elements = [];
const placeCache = new Map();
function indexOf(node) {
  if (!placeCache.has(node)) [...node.parentNode.childNodes].forEach((n, i) => placeCache.set(n, i));
  return placeCache.get(node);
}
// Tells the same part of the page at another width, or in dark.
function domPath(node, parent) {
  const top = elements[parent], path = [];
  for (let at = node; at && at !== top; at = at.parentNode ?? at.host) if (at.parentNode) path.unshift(indexOf(at));
  return path.join(".");
}

function add(layer, el) {
  if (layers.length >= MAX_LAYERS) { cut = true; return -1; }
  layers.push(layer);
  elements.push(el);
  return layers.length - 1;
}

// A text layer for some nodes in `el`. `whole` when they are all it has.
function addText(el, nodes, parent, whole) {
  const runs = runsOf(nodes);
  if (!runs.length) return;
  const ink = inkOf(nodes);
  if (!ink) return;
  const style = getComputedStyle(el);
  let at = ink;
  if (whole && !isInline(style)) {
    const r = el.getBoundingClientRect();
    const side = (name) => parseFloat(style[`padding${name}`]) + parseFloat(style[`border${name}Width`]) || 0;
    at = { x: r.left + side("Left"), y: r.top + side("Top"), w: r.width - side("Left") - side("Right"), h: r.height - side("Top") - side("Bottom") };
  }
  const lineHeight = parseFloat(style.lineHeight);
  // A box can be much taller than its words, or cut them off.
  const tall = ink.lines * (lineHeight || ink.h / ink.lines);
  if (at === ink || Math.abs(at.h - tall) > 1) {
    const middle = ink.y + ink.h / 2;
    at = { ...at, y: middle - tall / 2, h: tall };
  }
  const cutOff = style.textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1 || Number(style.webkitLineClamp) > 0 && el.scrollHeight > el.clientHeight + 1;
  if (cutOff) say("ellipsis");
  add({ kind: "text", parent, dom: domPath(nodes[0], parent), at: place(at), ink: round(ink.w), lines: ink.lines, lineHeight: round(tall / ink.lines), align: style.textAlign, rtl: style.direction === "rtl" || undefined, runs });
}

const CORNERS = ["TopLeft", "TopRight", "BottomRight", "BottomLeft"];
const SIDES = ["Top", "Right", "Bottom", "Left"];
const isClear = (color) => color === "transparent" || /[,/]\s*0\)$/.test(color) && /^rgba|\//.test(color);

function boxOf(el, style, rect, parent) {
  const layer = {
    kind: "box", parent, dom: domPath(el, parent), nodes: (el.shadowRoot ?? el).childNodes.length, tag: el.tagName.toLowerCase(), at: place(rect),
  };
  const role = words(el.getAttribute("role")).split(" ")[0];
  if (role) layer.role = role;
  const label = nameOf(el);
  if (label) layer.label = label;
  const level = Number(el.getAttribute("aria-level"));
  if (level) layer.level = level;
  if (el.getAttribute("aria-hidden") === "true" || role === "presentation" || role === "none") layer.hidden = el.getAttribute("aria-hidden") === "true";
  if (el.id || el.getAttribute("data-testid")) layer.id = el.getAttribute("data-testid") || el.id;
  if (el.matches("a:not([href])")) layer.tag = "span";
  if (el.matches("input")) layer.input = el.type;
  if (el.matches("section,form")) layer.named = Boolean(label);
  if (!isClear(style.backgroundColor)) layer.fill = style.backgroundColor;
  const widths = SIDES.map((s) => parseFloat(style[`border${s}Width`]) || 0);
  const drawn = SIDES.map((s, i) => widths[i] > 0 && !["none", "hidden"].includes(style[`border${s}Style`]) && !isClear(style[`border${s}Color`]));
  if (drawn.some(Boolean)) {
    layer.borders = SIDES.map((s, i) => (drawn[i] ? [round(widths[i]), style[`border${s}Color`]] : null));
    if (SIDES.some((s, i) => drawn[i] && ["dashed", "dotted", "double"].includes(style[`border${s}Style`]))) say("dashes");
  }
  const radii = CORNERS.map((c) => {
    const text = style[`border${c}Radius`].split(" ")[0], n = parseFloat(text) || 0;
    return round(Math.min(text.endsWith("%") ? n / 100 * Math.min(rect.width, rect.height) : n, Math.min(rect.width, rect.height) / 2));
  });
  if (radii.some((r) => r > 0)) layer.radii = radii;
  const opacity = Number(style.opacity);
  if (opacity < 1) layer.opacity = round(opacity);
  if (style.overflowX !== "visible" || style.overflowY !== "visible") layer.clip = true;
  if (["absolute", "fixed", "sticky"].includes(style.position)) layer.position = style.position;
  if (style.float !== "none") layer.position = "float";
  if (Number(style.zIndex)) layer.z = Number(style.zIndex);
  if (/flex|grid/.test(style.display)) {
    layer.flow = {
      display: style.display, direction: style.flexDirection, wrap: style.flexWrap !== "nowrap", justify: style.justifyContent, align: style.alignItems,
    };
  }
  const inside = SIDES.map((s, i) => round((parseFloat(style[`padding${s}`]) || 0) + widths[i]));
  if (inside.some((n) => n > 0)) layer.inside = inside;
  const own = links(el);
  if (Object.keys(own).length) layer.links = own;
  const gone = [];
  if (style.boxShadow !== "none" && !/^(rgba\(0, 0, 0, 0\) 0px 0px 0px 0px(, )?)+$/.test(style.boxShadow)) gone.push("shadow");
  if (/gradient\(/.test(style.backgroundImage)) gone.push("gradient");
  if (/url\(/.test(style.backgroundImage)) gone.push("backgroundImage");
  if (style.filter !== "none" || (style.backdropFilter ?? "none") !== "none") gone.push("filter");
  if (/^matrix\(/.test(style.transform)) {
    const [a, b, c, d] = style.transform.slice(7).split(",").map(Number);
    if (Math.abs(b) > 0.001 || Math.abs(c) > 0.001 || a < 0 || d < 0) gone.push("rotation");
  } else if (/^matrix3d/.test(style.transform) || (style.rotate ?? "none") !== "none") gone.push("rotation");
  for (const part of ["::before", "::after"]) {
    const p = getComputedStyle(el, part);
    if (p.content === "none" || p.content === "normal" || p.display === "none") continue;
    if (/^"[^"]*[^\s"][^"]*"$/.test(p.content)) gone.push("addedText");
    else if (!isClear(p.backgroundColor) || p.backgroundImage !== "none" || parseFloat(p.borderTopWidth) > 0 || parseFloat(p.borderBottomWidth) > 0 || /url\(/.test(p.content)) gone.push("decoration");
  }
  if (style.display === "list-item" && style.listStyleType !== "none") gone.push("bullet");
  if (gone.length) layer.lost = gone;
  return layer;
}

// MARK: Pictures

const wanted = new Map();
// The key of an image, which is read once however often it is shown.
function imageKey(url) {
  if (!wanted.has(url)) wanted.set(url, `image-${wanted.size + 1}`);
  return wanted.get(url);
}

function base64(bytes) {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

async function readImages() {
  let total = 0;
  for (const [url, key] of wanted) {
    try {
      const reply = await fetch(url, { signal: AbortSignal.timeout(5000) });
      if (!reply.ok) throw new Error();
      const bytes = new Uint8Array(await reply.arrayBuffer());
      if (bytes.length > MAX_IMAGE_BYTES || total + bytes.length > MAX_IMAGES_BYTES) throw new Error();
      total += bytes.length;
      images[key] = base64(bytes);
    } catch {
      // Another site's, most often. The app that runs this may be able to read it.
      missing.push({ key, url: /^https?:/.test(url) ? url : undefined });
    }
  }
}

// An SVG with the look its page's styles give it, to stand on its own.
function svgOf(el, rect) {
  const copy = el.cloneNode(true);
  const [from, to] = [[el, ...el.querySelectorAll("*")], [copy, ...copy.querySelectorAll("*")]];
  if (from.length > 400) return null;
  const { color } = getComputedStyle(el);
  from.forEach((source, i) => {
    const style = getComputedStyle(source), target = to[i];
    if (style.display === "none") { target.setAttribute("display", "none"); return; }
    if (source.matches("defs,defs *,title,desc,use")) return;
    target.removeAttribute("class");
    target.removeAttribute("style");
    for (const name of ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "fill-rule", "opacity", "fill-opacity", "stroke-opacity"]) {
      let value = style.getPropertyValue(name).replace(/px$/, "");
      if (value === color) value = "currentColor";
      // The import takes black for "whatever color is around it".
      else if (value === "rgb(0, 0, 0)") value = "rgb(1, 1, 1)";
      if (value) target.setAttribute(name, value);
    }
  });
  for (const use of copy.querySelectorAll("use")) {
    const id = use.getAttribute("href") ?? use.getAttribute("xlink:href") ?? "";
    const symbol = id.startsWith("#") && document.getElementById(id.slice(1));
    if (!symbol) return null;
    const shape = symbol.cloneNode(true);
    const defs = document.createElementNS("http://www.w3.org/2000/svg", "defs");
    defs.append(shape);
    copy.prepend(defs);
  }
  if (!copy.getAttribute("viewBox")) {
    const [w, h] = [parseFloat(el.getAttribute("width")), parseFloat(el.getAttribute("height"))];
    if (w > 0 && h > 0) copy.setAttribute("viewBox", `0 0 ${w} ${h}`);
  }
  copy.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  copy.setAttribute("width", rect.width);
  copy.setAttribute("height", rect.height);
  copy.removeAttribute("opacity");
  const text = new XMLSerializer().serializeToString(copy);
  return text.length < 200000 ? text : null;
}

function addPicture(el, style, rect, parent) {
  const layer = boxOf(el, style, rect, parent);
  layer.kind = "picture";
  if (el instanceof SVGElement) {
    layer.svg = svgOf(el, rect) ?? undefined;
    layer.color = style.color;
    layer.links = { ...layer.links, ...inheritedLinks(el) };
  } else if (el.tagName === "IMG") {
    const url = el.currentSrc || el.src;
    if (url && el.naturalWidth > 0) layer.image = imageKey(url);
    // The part shown when a picture has another shape than its box.
    layer.fit = style.objectFit;
    layer.natural = [el.naturalWidth, el.naturalHeight];
    if (el.getAttribute("alt") === "") layer.hidden = true;
  }
  add(layer);
}

// MARK: Form controls

// Controls draw their own text, so it isn't in the page's nodes.
function addField(el, style, rect, parent) {
  const layer = boxOf(el, style, rect, parent);
  layer.checked = el.checked || undefined;
  if (el.matches("input[type=checkbox],input[type=radio],input[type=range],input[type=color],input[type=file],meter,progress")) {
    layer.kind = "control";
    if (style.accentColor !== "auto") layer.accent = style.accentColor;
    add(layer);
    return;
  }
  if (el.matches("select")) layer.lost = [...(layer.lost ?? []), "menuArrow"];
  const index = add(layer, el);
  if (index < 0) return;
  // A password is never read.
  const typed = el.type === "password" ? (el.value ? "••••••••" : "") : el.matches("select") ? el.selectedOptions[0]?.text ?? "" : el.value;
  const isEmpty = !typed;
  const text = typed || el.getAttribute("placeholder") || "";
  if (!text.trim()) return;
  const look = isEmpty ? getComputedStyle(el, "::placeholder") : style;
  const side = (name) => (parseFloat(style[`padding${name}`]) || 0) + (parseFloat(style[`border${name}Width`]) || 0);
  const size = parseFloat(style.fontSize);
  const lineHeight = parseFloat(style.lineHeight) || size * 1.2;
  const inside = { x: rect.left + side("Left"), y: rect.top + side("Top"), w: rect.width - side("Left") - side("Right"), h: rect.height - side("Top") - side("Bottom") };
  const lines = el.matches("textarea") ? text.split("\n").length : 1;
  const top = el.matches("textarea") ? inside.y : inside.y + (inside.h - lineHeight) / 2;
  add({
    kind: "text", parent: index, dom: "", at: place({ ...inside, y: top, h: lines * lineHeight }), ink: round(inside.w), lines, lineHeight: round(lineHeight), align: style.textAlign,
    runs: [{ text: el.matches("textarea") ? text : words(text), ...lookOf(style), color: look.color || style.color, links: isEmpty ? {} : inheritedLinks(el), lost: [] }],
  });
}

// MARK: Walking the page

function visit(el, parent) {
  if (cut || el.matches("script,style,noscript,template,link,meta,title,head,br,wbr,datalist,option")) return;
  const style = getComputedStyle(el);
  if (style.display === "contents") { children(el, parent, style); return; }
  if (!isShown(el, style)) {
    // A box with no size of its own, as when all it has is positioned.
    if (style.display === "none" || style.visibility !== "visible" || Number(style.opacity) === 0) return;
  }
  const rect = el.getBoundingClientRect();
  if (isOnlyRead(style, rect)) { if (words(el.textContent) && !el.closest(INTERACTIVE)) say("onlyRead"); return; }
  if (style.position === "absolute" || style.position === "fixed") {
    if (rect.right <= 0 || rect.left >= innerWidth || rect.bottom + scrollY <= 0) return;
  }
  if (el.matches("input[type=hidden]")) return;
  if (el instanceof SVGElement || el.matches("img")) { if (rect.width > 0 && rect.height > 0) addPicture(el, style, rect, parent); return; }
  if (el.matches("video,canvas,iframe,object,embed,audio")) {
    if (rect.width > 1 && rect.height > 1) add({ ...boxOf(el, style, rect, parent), kind: "embed" });
    return;
  }
  if (el.matches("input,select,textarea,meter,progress")) { addField(el, style, rect, parent); return; }
  const index = add(boxOf(el, style, rect, parent), el);
  if (index >= 0) children(el, index, style);
}

function children(el, index) {
  if (isWords(el)) {
    const nodes = inner(el).filter((n) => n.nodeType !== Node.COMMENT_NODE);
    if (nodes.length) addText(el, nodes, index, true);
    return;
  }
  let line = [];
  const flush = () => {
    if (line.some(hasWords)) {
      // An element alone, such as a badge or a link, keeps its own box.
      const alone = line.filter((n) => n.nodeType === Node.ELEMENT_NODE || hasWords(n));
      if (alone.length && alone.every((n) => n.nodeType === Node.ELEMENT_NODE)) alone.forEach((n) => visit(n, index));
      else addText(el, line, index, false);
    }
    line = [];
  };
  for (const node of inner(el)) {
    if (node.nodeType === Node.TEXT_NODE) { line.push(node); continue; }
    if (node.nodeType !== Node.ELEMENT_NODE) continue;
    const style = getComputedStyle(node);
    if (style.display === "none") continue;
    if (node.tagName === "BR" || (isInline(style) && !isPicture(node) && isWords(node))) line.push(node);
    else { flush(); visit(node, index); }
  }
  flush();
}

// How apps with a switch of their own say that they are dark.
const DARK = ".dark,[data-theme=dark],[data-mode=dark],[data-color-mode=dark],[data-bs-theme=dark]";

const back = await settle();
try {
  [...document.styleSheets, ...(document.adoptedStyleSheets ?? [])].forEach(readSheet);
  visit(document.body, -1);
  await readImages();
  const bodyStyle = getComputedStyle(document.body), rootStyle = getComputedStyle(root);
  const page = isClear(rootStyle.backgroundColor) ? [document.body, bodyStyle] : [root, rootStyle];
  if (/gradient\(|url\(/.test(page[1].backgroundImage)) say("pageBackground");
  return JSON.stringify({
    version: 1,
    url: location.origin + location.pathname,
    title: document.title,
    width: innerWidth,
    viewHeight: innerHeight,
    height: Math.max(innerHeight, Math.ceil(document.body.getBoundingClientRect().bottom + scrollY), root.scrollHeight),
    fill: isClear(page[1].backgroundColor) ? "#ffffff" : page[1].backgroundColor,
    fillLinks: links(page[0]).background ?? [],
    dark: matchMedia("(prefers-color-scheme: dark)").matches || root.matches(DARK) || document.body.matches(DARK),
    webFonts: [...new Set([...(document.fonts ?? [])].filter((f) => f.status === "loaded").map((f) => f.family.replace(/^["']|["']$/g, "")))],
    layers, images, missing, lost, cut,
  });
} finally {
  back();
}
