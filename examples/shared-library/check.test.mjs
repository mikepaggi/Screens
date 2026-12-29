// Updates one Systems library used by two Screens projects, as README.md does.
// Run with `node --test examples/shared-library/check.test.mjs`. It works on a
// temporary copy. SYSTEMS_BIN and SCREENS_BIN name the two commands, if they
// are not on the PATH.
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import { cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { after, test } from "node:test"

const here = import.meta.dirname
const work = mkdtempSync(path.join(tmpdir(), "shared-library-"))
after(() => rmSync(work, { recursive: true }))
cpSync(path.join(here, "cards"), path.join(work, "cards"), { recursive: true })
cpSync(path.join(here, "updates"), path.join(work, "drafts"), { recursive: true })
cpSync(path.join(here, "breaking"), path.join(work, "drafts/breaking"), { recursive: true })
const projects = ["orders", "shop"]
for (const name of projects) {
  cpSync(path.join(here, `${name}.screens`), path.join(work, `${name}.screens`), { recursive: true })
  // Without its library, so that the first test can attach it.
  const manifest = path.join(work, `${name}.screens/screens.json`)
  const { libraries, ...rest } = JSON.parse(readFileSync(manifest, "utf8"))
  assert.deepEqual(libraries, [{ path: "../cards" }])
  writeFileSync(manifest, JSON.stringify(rest, null, 2))
}

const at = (file) => path.join(work, file)
const read = (file) => JSON.parse(readFileSync(at(file), "utf8"))

/** Runs a command with `--json` and returns its report. */
function run(bin, args, code = 0) {
  const done = spawnSync(bin, ["--json", ...args], { cwd: work, encoding: "utf8" })
  assert.ifError(done.error)
  assert.equal(done.status, code, `${bin} ${args.join(" ")}\n${done.stdout}${done.stderr}`)
  return JSON.parse(done.stdout || done.stderr)
}
const systems = (args, code) => run(process.env.SYSTEMS_BIN ?? "systems", ["-C", "cards", ...args], code)
const screens = (name, args, code) => run(process.env.SCREENS_BIN ?? "screens", ["-C", `${name}.screens`, ...args], code)

/** Every file in a folder with its hash, to show what a command wrote. */
function files(folder) {
  const found = {}
  for (const entry of readdirSync(at(folder), { recursive: true, withFileTypes: true })) {
    if (!entry.isFile()) continue
    const file = path.join(entry.parentPath, entry.name)
    const name = path.relative(work, file).replaceAll("\\", "/")
    found[name] = createHash("sha256").update(readFileSync(file)).digest("hex")
  }
  return found
}
const everything = () => files(".")
function changed(before, now) {
  const names = new Set([...Object.keys(before), ...Object.keys(now)])
  return [...names].filter((name) => before[name] !== now[name]).sort()
}

/** What a project's cards and images come out as, by layer. */
function values(name) {
  const layers = {}
  const visit = (node) => {
    if (node.src) {
      const file = path.posix.join(`${name}.screens`, node.src)
      layers[node.id] = { file, sha256: files(path.dirname(file))[file] }
    } else if (node.component) {
      layers[node.id] = { height: node.rect.h, radius: node.radius, fill: node.fill }
    }
    node.children?.forEach(visit)
  }
  screens(name, ["inspect", name]).screen.children.forEach(visit)
  return layers
}

/** Checks that a project has these errors and no others. The Card's own SVG
 * mark also gives warnings, as Screens can't draw it. */
function assertErrors(name, expected = []) {
  const report = screens(name, ["validate"], expected.length ? 1 : 0)
  const found = report.diagnostics.filter((d) => d.severity === "error")
  assert.deepEqual(found.map(({ code, file, node }) => ({ code, file, node })), expected)
  return found
}

const update = [
  "components", "apply", "drafts/card.json", "drafts/notice.json",
  "--image", "assets/mark.svg=drafts/mark.svg", "--image", "assets/alert.svg=drafts/alert.svg"
]
const updated = ["cards/assets/alert.svg", "cards/assets/mark.svg", "cards/components/card.json", "cards/components/notice.json"]
const green = "#14532d"
const blue = "#1d4ed8"

let before

test("two projects attach one library and resolve its values", () => {
  const library = files("cards")
  for (const name of projects) {
    // The folder is given from where the command runs.
    const plan = screens(name, ["library", "attach", "cards"])
    assert.equal(plan.path, "../cards")
    assert.deepEqual(plan.overrides, name === "shop" ? ["color.brand"] : [])
    assertErrors(name)
  }
  assert.deepEqual(files("cards"), library)

  before = Object.fromEntries(projects.map((name) => [name, values(name)]))
  console.log("Before the update", JSON.stringify(before, null, 2))
  const mark = { file: "cards/assets/mark.svg", sha256: library["cards/assets/mark.svg"] }
  const own = { file: "shop.screens/assets/shop.png", sha256: files("shop.screens")["shop.screens/assets/shop.png"] }
  assert.deepEqual(before, {
    orders: {
      summary: { height: 80, radius: 0, fill: green },
      "summary/badge": mark,
      selected: { height: 80, radius: 12, fill: green },
      "selected/badge": mark
    },
    shop: {
      featured: { height: 48, radius: 12, fill: blue },
      "featured/badge": own,
      product: { height: 48, radius: 0, fill: null },
      "product/card": { height: 48, radius: 0, fill: blue },
      "product/card/badge": own,
      plain: { height: 80, radius: 0, fill: blue },
      "plain/badge": mark
    }
  })
})

test("a preview changes neither the library nor the projects", () => {
  const disk = everything()
  const preview = systems([...update, "--check"])
  assert.equal(preview.check, true)
  assert.deepEqual(preview.changes.map((c) => `cards/${c.file}`), updated)
  assert.equal(preview.contract.valid, true)
  assert.deepEqual(everything(), disk)
  for (const name of projects) assert.deepEqual(values(name), before[name])
})

test("an applied update reaches both projects and keeps what they own", () => {
  const disk = everything()
  const { plan } = systems([...update, "--check"])
  systems([...update, "--plan", plan, "--overwrite"])
  assert.deepEqual(changed(disk, everything()), updated)
  for (const name of projects) assertErrors(name)

  const now = Object.fromEntries(projects.map((name) => [name, values(name)]))
  console.log("After the update", JSON.stringify(now, null, 2))
  const mark = { file: "cards/assets/mark.svg", sha256: files("cards")["cards/assets/mark.svg"] }
  assert.notEqual(mark.sha256, before.orders["summary/badge"].sha256)
  const { orders, shop } = structuredClone(before)
  orders["summary/badge"] = orders["selected/badge"] = shop["plain/badge"] = mark
  // The compact size is taller. The shop's color and picture are still its own.
  for (const layer of ["featured", "product", "product/card"]) shop[layer].height = 56
  assert.deepEqual(now, { orders, shop })
})

test("edits in a project use the new slot and component, and leave the library alone", () => {
  const disk = everything()
  const add = (name, node, ...to) => screens(name, ["add-node", name, JSON.stringify({ type: "instance", ...node }), ...to])
  add("shop", { id: "gift", component: "icon", props: { file: "assets/shop.png" } }, "--parent", "featured", "--slot", "actions")
  screens("shop", ["tokens", "set", "color.brand=#7c2d12"])
  add("orders", { id: "late", component: "notice" }, "--parent", "page")
  screens("orders", ["tokens", "create", "color.late=#7c2d12"])
  assert.deepEqual(changed(disk, everything()), [
    "orders.screens/screens/orders.json",
    "orders.screens/tokens/tokens.tokens.json",
    "shop.screens/screens/shop.json",
    "shop.screens/tokens/shop.tokens.json"
  ])
  for (const name of projects) assertErrors(name)
  const shop = values("shop")
  assert.equal(shop.gift.file, "shop.screens/assets/shop.png")
  assert.equal(shop.plain.fill, "#7c2d12")
  // Notice holds a compact Card with a picture of its own.
  const orders = values("orders")
  assert.deepEqual(orders["late/card"], { height: 56, radius: 0, fill: green })
  assert.equal(orders["late/card/badge"].file, "cards/assets/alert.svg")

  // What the slot doesn't allow is a warning at that layer.
  const saved = readFileSync(at("shop.screens/screens/shop.json"))
  add("shop", { id: "wrong", component: "card" }, "--parent", "featured", "--slot", "actions")
  const warnings = screens("shop", ["validate"]).diagnostics.filter((d) => d.code === "slot-limit")
  assert.deepEqual(warnings.map((d) => [d.file, d.node]), [["screens/shop.json", "wrong"]])
  writeFileSync(at("shop.screens/screens/shop.json"), saved)

  const edited = everything()
  for (const [name, ...args] of [
    ["shop", "look", "set", "card", "hover", "surface", "opacity", "0.5"],
    ["shop", "delete", "component", "card"],
    ["orders", "tokens", "set", "color.brand=#000000"]
  ]) {
    assert.match(screens(name, args, 2).error, /read-only/)
  }
  assert.deepEqual(everything(), edited)
})

test("both projects pass the accessibility checks and draw", () => {
  const library = files("cards")
  for (const name of projects) {
    const { diagnostics, readingOrder } = screens(name, ["a11y", name])
    assert.deepEqual(diagnostics, [])
    assert.equal(readingOrder[0].role, "heading")
    const pictures = readingOrder.slice(1).map((r) => `${r.role} ${r.name}`)
    assert.deepEqual(pictures, Array(name === "shop" ? 4 : 3).fill("image Brand"))
    const { images } = screens(name, ["export", "-o", at(`review-${name}`), "--a11y"])
    assert.deepEqual(images.map((i) => i.image), [`${name}.png`])
  }
  assert.deepEqual(files("cards"), library)
})

test("a component both have is an error in the project's file", () => {
  const notice = readFileSync(at("cards/components/notice.json"))
  mkdirSync(at("orders.screens/components"))
  writeFileSync(at("orders.screens/components/notice.json"), notice)
  const [error] = assertErrors("orders", [{ code: "duplicate-id", file: "components/notice.json", node: undefined }])
  assert.match(error.message, /\.\.\/cards\/components\/notice\.json/)
  rmSync(at("orders.screens/components"), { recursive: true })
  assertErrors("orders")

  // Twice in the library, it can't be updated until that is fixed.
  writeFileSync(at("cards/components/copy.json"), notice)
  assert.match(systems([...update, "--check"], 1).error, /notice/)
  rmSync(at("cards/components/copy.json"))
})

test("a breaking update is reported, and fails only in the project that relied on it", () => {
  const disk = everything()
  const card = ["components", "apply", "drafts/breaking/card.json"]
  // The library's own Notice uses the size that goes, so it has to change too.
  assert.match(systems([...card, "--check"], 1).error, /^notice .*bad-prop/)
  const both = [...card, "drafts/breaking/notice.json"]
  const { contract } = systems([...both, "--check"])
  assert.equal(contract.valid, false)
  assert.ok(contract.changes.some((c) => c.severity === "breaking" && c.component === "card" && c.field === "props.size.options"))
  assert.deepEqual(everything(), disk)

  systems([...both, "--overwrite"])
  assert.deepEqual(changed(disk, everything()), ["cards/components/card.json", "cards/components/notice.json"])
  assertErrors("orders")
  const found = assertErrors("shop", [
    { code: "bad-prop", file: "screens/shop.json", node: "featured" },
    { code: "bad-prop", file: "screens/shop.json", node: "product/card" }
  ])
  for (const { message } of found) assert.equal(message, 'prop `size` must be one of regular, found "compact"')
})
