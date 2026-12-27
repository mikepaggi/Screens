# Bringing in a design system's tokens

Screens reads tokens from [DTCG](https://www.designtokens.org) JSON, and
converts CSS variables to it. If your design system has neither, use the first of
these that fits:

1. [Find a file you can import](#1-find-a-file-you-can-import)
2. [Ask an agent to convert the source](#2-ask-an-agent-to-convert-the-source)
3. [Start without tokens](#3-start-without-tokens)

Then [check the result](#check-the-result).

Setting up a project names the files that look like tokens but can't be imported.

## 1. Find a file you can import

Look here before converting anything:

| Look for | Where |
| --- | --- |
| CSS with `--names` | The package's `dist` or `css` folder, even when you use it from JavaScript or Sass |
| `*.tokens.json`, or the JSON that Style Dictionary reads | The package, or its repository, often in a folder called `tokens` |
| The source of generated code | A comment at the top of the Swift, Kotlin or XML file often names the tool or repository it came from |

```sh
screens -C my-app.screens tokens import path/to/tokens.css
```

An agent connected to [the MCP server](mcp.md) can do the same with
`screens_import_tokens`, which also puts the file back if it adds errors.

The command lists what it skipped, with the reason. For CSS, expect to lose:

- **Shadows, easing and `calc()`,** and values that combine several variables.
- **Variables that refer to a missing one.** If the reason is that a variable "is not
  in the file", find the file that has it, often called `base`, `core` or
  `primitives`, and import them together, as below. Tailwind's built-in colors, such
  as `var(--color-blue-300)`, are in none of your files.
- **Variables that refer to themselves,** directly or through others, such as
  `--font-sans: var(--font-sans)`. The real value is often set at run time. If the
  file has it in another block, that one is used.

Variables that refer to a skipped one are skipped too.

Dark values become [a mode](../spec/format-v0.md#collections-and-modes). The
command says which selectors it took them from. `.dark` and `[data-theme=dark]`
are only names, so check that they are the theme you want. Other themes are
skipped.

If the project already has dark values for some of the tokens, a source with a dark
theme replaces them. One without a dark theme leaves them as they are, and the
command lists those tokens. Check that they still go with the new light values.

When there is both a `--color-text` and a `--color-text-muted`, the first becomes
[`color.text.$root`](../spec/format-v0.md#a-group-with-a-value-of-its-own).

Tokens that can't be used are skipped too, with those that refer to them. The most
common are a `$value` with one value for each mode, such as
`{"light": …, "dark": …}`: put each mode's values in
[a file of its own](../spec/format-v0.md#collections-and-modes).

JSON can be DTCG, with `$value` and `$type`, or Style Dictionary's older format,
with `value` and `type`. If the design system has several JSON files, or several CSS
files, import them together, without the ones for another theme:

```sh
screens -C my-app.screens tokens import colors.json semantic.json --name acme
```

If the dark theme has JSON files of its own, give each with `--dark`, and they become
a mode. Leave out other themes, such as high contrast:

```sh
screens -C my-app.screens tokens import light/*.json --dark dark/colors.json --dark dark/semantic.json --name acme
```

New Project and [`init --from`](cli.md#init-dir---name-name---from-folder) do all this
by themselves, for JSON files in a folder such as `tokens` or with a name such as
`colors.json` or `theme-light.json`. When there are several brands, check that they
picked yours.

## 2. Ask an agent to convert the source

This works for Swift, Kotlin, Sass, JavaScript themes, Xcode color sets and
Android XML. Give this to an agent that can read the source, and that has the MCP server or can
run `screens`:

```text
Convert our design system's tokens to DTCG JSON for the Screens project at
<project>.screens. The source is <folder or files>.

- Read the "Tokens" and "Collections and modes" sections of
  https://github.com/mikepaggi/Screens/blob/main/spec/format-v0.md first.
- Save it with the screens_import_tokens tool, as `document`. If you don't have
  that tool, write tokens/<name>.tokens.json. Keep the source's names and its
  aliases.
- Copy values exactly. Write pt, dp and sp as px, with the same number.
- Put dark values in a mode, not in separate tokens.
- Only read the source. Don't run it.
- If you have to work out a value, say how in the token's $extensions:
  {"io.github.mikepaggi.screens.source": {"inferred": "measured in a screenshot"}}
  Never guess one: leave the token out.
- In the same key on the document's top group, list the files you converted:
  {"files": ["Sources/Theme.swift"]}. Never give a full path.
- If you wrote the file yourself, add it to the project's resolver file, if it has
  one. Then run `screens -C <project>.screens fmt`, then `validate`, and fix the
  errors.
- Finish with a list of what you left out and what you inferred, with reasons.
```

If several projects use the design system, have the agent write to a folder of its
own and [attach it](cli.md#library-attach-folder---check----force) to each.

## 3. Start without tokens

If there is no design system yet, only colors and sizes in code, start with none.
Add them as you design:

```sh
screens -C my-app.screens promote-token home card fill color.brand.primary
```

[`promote-token`](cli.md#promote-token-screen-node-field-token---breakpoint-name)
turns a value on a layer into a token.
[`tokens create`](cli.md#tokens-create-tokenvalue---force) makes one that no layer has yet.

## Check the result

A valid file can still have wrong values, so compare it with the source:

- `screens validate` finds broken references.
- `screens tokens list` shows every value. Check a few of each kind, and those
  with an alias. Add `-m color-mode=dark` for a mode.
- Tokens marked as inferred, in `tokens list` and in the app's Library, need a
  person to look at them. Contrast checks can only be as right as the colors.

## When the design system changes

Import or convert it again. See what would change first:

```sh
screens -C my-app.screens tokens import path/to/tokens.css --check
```

This lists the tokens that would be added, changed and removed, and the screens
that use a removed one.

**Importing replaces the whole file.** If someone changed it since the last import,
the command stops and says so; `--overwrite` goes ahead. Keep your own tokens in
another file in `tokens/`.

Why it works this way, and what we plan to add:
[Decision: design systems without token JSON](decisions/token-sources.md).
