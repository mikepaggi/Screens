// Run in the application checkout with its own TypeScript installation.
const { execFileSync } = require("node:child_process")
const { readFileSync } = require("node:fs")
const { createRequire } = require("node:module")
const path = require("node:path")

function check(contract, component, entry, project) {
  const ts = createRequire(path.resolve("package.json"))("typescript")
  const file = path.resolve(entry)
  const preview = execFileSync(process.env.SYSTEMS_BIN || "systems", [
    "-C", path.dirname(path.resolve(contract)), "generate", "typescript",
    "--contract", path.resolve(contract), "--check", "--json"
  ], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 16 * 1024 * 1024 })
  const binding = JSON.parse(readFileSync(contract, "utf8")).components[component]?.bindings.react
  if (!binding) throw Error("Expected a react binding for " + component)

  // Use fresh generated types even when the app has an outdated dist/ folder.
  const generated = JSON.parse(preview).outputs[0].content
  const virtual = file + ".systems.d.ts"
  let options = { target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.Preserve }
  const message = d => ts.flattenDiagnosticMessageText(d.messageText, "\n")
  if (project) {
    const config = ts.readConfigFile(project, ts.sys.readFile)
    if (config.error) throw Error(message(config.error))
    const parsed = ts.parseJsonConfigFileContent(config.config, ts.sys, path.dirname(path.resolve(project)))
    if (parsed.errors.length) throw Error(parsed.errors.map(message).join("\n"))
    options = parsed.options
  }
  Object.assign(options, { strict: true, strictNullChecks: true, exactOptionalPropertyTypes: true, noCheck: false, noEmit: true })
  const host = ts.createCompilerHost(options)
  const read = host.readFile
  host.readFile = name => name === virtual ? generated : read(name)
  const program = ts.createProgram([file, virtual], options, host)
  const checker = program.getTypeChecker()
  const source = program.getSourceFile(file)
  if (!source || source.isDeclarationFile) throw Error("Expected an implementation source file")
  const report = {
    component, framework: "react", export: binding.name, mapping: binding.props,
    issues: [], unverified: ["runtime defaults", "slots", "visual states", "rendering", "accessibility"]
  }
  function issue(kind, node, field, guidance) {
    const src = node.getSourceFile()
    const { line, character } = src.getLineAndCharacterOfPosition(node.getStart())
    report.issues.push({ kind, source: src.fileName, line: line + 1, column: character + 1, field, guidance })
    return report
  }
  const diagnostics = ts.getPreEmitDiagnostics(program)
  if (diagnostics.length) {
    throw Error(ts.formatDiagnostics(diagnostics, host))
  }
  function exported(module, name) {
    const symbol = checker.getSymbolAtLocation(module)
    return symbol && checker.getExportsOfModule(symbol).find(s => s.name === name)
  }
  const declaration = exported(program.getSourceFile(virtual), binding.name + "Props")
  const expected = checker.getDeclaredTypeOfSymbol(declaration)
  let symbol = exported(source, binding.name)
  if (!symbol) return issue("mismatch", source, binding.name, "Restore the named component export or update the react binding.")
  if (symbol.flags & ts.SymbolFlags.Alias) {
    const typeOnly = checker.getTypeOnlyAliasDeclaration?.(symbol) ||
      symbol.declarations?.find(d => d.isTypeOnly || d.parent?.parent?.isTypeOnly)
    if (typeOnly) return issue("mismatch", typeOnly, binding.name, "Export a runtime value instead of a type.")
    symbol = checker.getAliasedSymbol(symbol)
  }
  const node = symbol.valueDeclaration
  if (!node || node.getSourceFile().isDeclarationFile || ts.getCombinedModifierFlags(node) & ts.ModifierFlags.Ambient) {
    return issue("unsupported", source, binding.name, "Provide an implementation instead of a declaration.")
  }
  const fn = checker.getTypeOfSymbolAtLocation(symbol, node)
  const dynamic = t => !!(t.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown))
  if (dynamic(fn)) return issue("dynamic", node, binding.name, "Give the export a concrete function signature.")
  const calls = fn.getCallSignatures()
  if (calls.length !== 1 || calls[0].typeParameters || calls[0].thisParameter || fn.isUnion()) {
    return issue("unsupported", node, binding.name, "Expose one non-generic function signature.")
  }
  const [props, ...rest] = calls[0].parameters
  if (!props || rest.length || props.valueDeclaration?.dotDotDotToken) {
    return issue("unsupported", node, binding.name, "Expose a single props parameter.")
  }
  const actual = checker.getTypeOfSymbolAtLocation(props, node)
  if (dynamic(actual) || actual.getStringIndexType()) {
    return issue("dynamic", node, binding.name, "Declare concrete named props without a catch-all index.")
  }
  if ((!actual.isIntersection() && !(actual.flags & ts.TypeFlags.Object)) || actual.getCallSignatures().length) {
    return issue("unsupported", node, binding.name, "Expose a single object type for props.")
  }
  // Structural assignment alone allows a missing optional key. Check names too.
  for (const key of expected.getProperties()) {
    const prop = actual.getProperty(key.name)
    if (!prop) {
      issue("mismatch", node, key.name, "Add the mapped prop " + key.name + " or fix the react mapping.")
      continue
    }
    const location = prop.valueDeclaration || node
    const have = checker.getTypeOfSymbolAtLocation(prop, location)
    const want = checker.getTypeOfSymbolAtLocation(key, key.valueDeclaration)
    if (dynamic(have)) {
      issue("dynamic", location, key.name, "Replace any or unknown with an explicit prop type.")
    } else if (!checker.isTypeAssignableTo(want, have)) {
      issue("mismatch", location, key.name, "Accept " + checker.typeToString(want) + " instead of " + checker.typeToString(have) + ".")
    }
  }
  for (const key of actual.getProperties()) {
    const allowed = expected.getProperty(key.name)
    if (!(key.flags & ts.SymbolFlags.Optional) && (!allowed || allowed.flags & ts.SymbolFlags.Optional)) {
      issue("mismatch", key.valueDeclaration || node, key.name, "Make " + key.name + " optional or supply it in an application wrapper.")
    }
  }
  if (!report.issues.length && !checker.isTypeAssignableTo(expected, actual)) {
    issue("mismatch", node, binding.name, "Accept the entire generated props object, including omitted fields.")
  }
  return report
}

try {
  const args = process.argv.slice(2)
  if (args.length < 3 || args.length > 4) throw Error("Usage: node check.cjs CONTRACT.json COMPONENT SOURCE [tsconfig.json]")
  const result = check(...args)
  result.compatible = result.issues.length === 0
  console.log(JSON.stringify(result, null, 2))
  if (!result.compatible) process.exitCode = 1
} catch (error) {
  console.error(error.message)
  process.exitCode = 2
}
