const assert = require("node:assert/strict")
const { spawnSync } = require("node:child_process")
const { readFileSync, writeFileSync, mkdtempSync, rmSync } = require("node:fs")
const { tmpdir } = require("node:os")
const path = require("node:path")
const { test, after } = require("node:test")

const directory = mkdtempSync(path.join(tmpdir(), "systems-card-"))
after(() => rmSync(directory, { recursive: true }))
const contract = path.resolve(__dirname, "../../examples/cards/contract.json")
const card = readFileSync(path.resolve(__dirname, "../../examples/implementation/Card.ts"), "utf8")
const entry = path.join(directory, "Card.ts")

function run(source, code) {
  writeFileSync(entry, source)
  const result = spawnSync(process.execPath, [path.join(__dirname, "check.cjs"), contract, "card", entry], { encoding: "utf8" })
  assert.equal(result.status, code, result.stderr + result.stdout)
  const report = JSON.parse(result.stdout)
  assert.equal(report.component, "card")
  assert.equal(report.mapping.icon, "iconSrc")
  assert.equal(report.compatible, code === 0)
  return report
}

test("independent Card accepts every prop but defaults and hover still need tests", () => {
  const report = run(card, 0)
  assert.ok(report.unverified.includes("runtime defaults"))
  assert.ok(report.unverified.includes("visual states"))
})

for (const [title, source, kind, field, guidance] of [
  ["renamed optional icon", card.replaceAll("iconSrc", "image"), "mismatch", "iconSrc", /mapped prop/],
  ["regular usage cannot reveal removed compact", card.replace(' | "compact"', ''), "mismatch", "size", /compact/],
  ["extra required prop", card.replace("interface Props {", "interface Props {\n  id: string").replace("Card({ size:", 'Card({ id: "one", size:'), "mismatch", "id", /optional/],
  ["dynamic prop", card.replace("iconSrc?: string", "iconSrc?: any"), "dynamic", "iconSrc", /explicit/],
  ["generic function", card.replace("function Card(", "function Card<T>("), "unsupported", "Card", /non-generic/],
  ["type-only export", card.replace("export function", "function") + "\nexport type { Card }", "mismatch", "Card", /runtime value/],
  ["missing export", card.replace("export function", "function"), "mismatch", "Card", /export/]
]) {
  test(title, () => {
    const [issue] = run(source, 1).issues
    assert.equal(issue.kind, kind)
    assert.equal(issue.field, field)
    assert.match(issue.guidance, guidance)
    assert.equal(issue.source, entry)
    assert.ok(issue.line > 0 && issue.column > 0)
  })
}
