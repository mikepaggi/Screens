# Update components and images

`systems components apply` adds or replaces whole component definitions and
local images in a library. Preview with `--check`, review, then apply. It
works on a standalone library and refuses a Screens project.

## Try it

This gives the [Card sample](examples/cards) an actions slot, a taller compact
size and a new mark, and adds a Notice component with its own image. Work on a
copy, from the repository root.

```sh
cp -R systems/examples/cards /tmp/cards
cd systems/examples/updates
systems -C /tmp/cards components apply card.json notice.json --image assets/mark.svg=mark.svg --image assets/alert.svg=alert.svg --check
```

Input files are relative to the shell's working directory. The part of
`--image` before `=` is the destination in the library. The preview ends with
a plan ID. Repeat the command with that ID and `--overwrite` in place of
`--check` to apply it.

- A definition goes in the file that already defines its `id`, or in
  `components/<id>.json`. Give everything that has to change together in one
  command, such as a component and the image it needs.
- Files are saved exactly as given. Definitions are not reformatted.
- `--overwrite` is required to replace a file. Without it nothing is written,
  including the new files in the same command.
- `--plan ID` applies only the change that was previewed. It fails if the
  library's components, tokens or replaced files, or any input, differ now.
  Leave it out to apply without comparing.
- Repeating an applied update reports the files as unchanged and writes nothing.

## Read the preview

With `--json`, and over MCP, the report has these fields. Applying returns the
same report.

| Field | Meaning |
| --- | --- |
| `check` | Whether this was a preview |
| `plan` | The ID for `--plan` |
| `changes` | One entry per file with `file`, `replaces`, `kind`, `before`, `after`, `uses` and `affects` |
| `unchanged` | Proposed files that match the library already |
| `contract` | [Changes to public inputs](compatibility.md#library-ci), such as a removed prop or a tighter slot. Null if the library had no valid contract to compare with |
| `warnings` | Things to review, such as values a project has to supply |

- A `component` change has its `id`, both documents, and `fields` with each
  field that differs. A field missing on one side has no `before` or `after`.
- An `image` change identifies each side by `format`, `bytes`, `width`,
  `height` and `sha256`. The contents are never included.
- `uses` lists the fields in this library that refer to the component or image
  directly. `affects` adds the components that contain those.

Breaking contract changes don't stop an update. Look for `"valid": false`
under `contract` before you apply, and use
[usage checks](compatibility.md#application-ci) for known applications.

## What is checked

The library is checked as it would be after the update. An update that leaves
any component or token error is refused, even if the error was there before, so
a repair has to fix everything at once.

- Definitions get the checks that `components inspect` runs: IDs, props,
  slots, variants, states, nested components, and token and image references.
- Images are PNG, JPEG, GIF, WebP or SVG files whose contents match the
  extension. Raster files must have a size and be complete. Pixels are not
  decoded. Copy other files, such as Lottie animations and fonts, yourself.
- Destinations stay under `components/` and `assets/`. Links, folders holding
  a Screens project, and names that differ from an existing one only in case
  are refused. No other file is touched.
- The library is read again just before saving. If a write fails, Systems tries
  to put back the earlier files. It does not lock out other writers or recover
  from a crash.

Renaming, deleting and editing single layers are not supported.

## Check the projects that use it

Systems only sees this library. It can't list the projects that attach it or
promise that they still work. Layout, fonts, contrast and rendering are checked
by Screens. After applying, for each project you know of:

1. Review the library's changes with `git diff`, and look at replaced images.
2. Run `screens -C app.screens validate`. It reports instances that pass a
   removed prop or an unsupported value.
3. Look at the affected screens with `screens -C app.screens export`. Values and
   images that the project sets itself stay as they were.

[Update a library that two projects share](../examples/shared-library/README.md)
goes through this with two sample projects, from the preview to adopting the
update, and shows one that breaks a project.

Screens doesn't draw SVG or WebP images yet, so the preview warns about them.
Use PNG, JPEG or GIF for images that designers need to see there.

## MCP

`systems_apply_components` takes `definitions`, `images`, `plan`, `overwrite`
and `check`. Paths are relative to the library and must stay inside it, so keep
drafts in a folder such as `drafts/`.

```json
{
  "definitions": ["drafts/card.json"],
  "images": ["assets/mark.svg=drafts/mark.svg"],
  "check": true
}
```

On a server started with `--check`, every call is a preview.
