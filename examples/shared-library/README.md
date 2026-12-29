# Update a library that two projects share

One [Systems](../../systems/README.md) library, the
[Card sample](../../systems/examples/cards), and two Screens projects that
attach it:

- `orders.screens` uses the Card as the library has it.
- `shop.screens` has its own `color.brand` and its own picture, and uses the
  compact size, once on the screen and once inside its Product component.

This walkthrough updates the Card, checks both projects before anyone adopts
the change, and then tries an update that breaks one of them. Each project has
to be checked by name: a library can't tell who uses it.

## Set up

From the repository root, install both commands and make a copy to work on. Each
folder gets its own Git repository, as it would have in a team. You need Git set
up with your name and email.

```sh
cargo install --path systems/cli
cargo install --path crates/screens-cli
work=$(mktemp -d)
cp -R systems/examples/cards examples/shared-library/*.screens "$work"
cp -R systems/examples/updates "$work/drafts"
cp -R examples/shared-library/breaking "$work/drafts/breaking"
cd "$work"
screens -C orders.screens library attach cards
screens -C shop.screens library attach cards
for repo in cards orders.screens shop.screens; do
  git -C "$repo" init -q -b main
  git -C "$repo" add .
  git -C "$repo" commit -q -m "Start"
done
```

Stay in this folder for the rest. Save how the projects look now, to compare
later.

```sh
screens -C orders.screens validate
screens -C shop.screens validate
screens -C orders.screens export -o before
screens -C shop.screens export -o before-shop
```

Both have 0 errors. The `image-unsupported` warnings are expected: the Card's
mark is an SVG, which Screens doesn't draw in an image layer yet, so it shows as
a magenta cross. The shop's own PNG is drawn.

## Maintainer: propose an update

Work on a branch, so that projects on `main` keep the current library until you
have checked them. Preview first. Nothing is written.

```sh
git -C cards switch -q -c taller-card
systems -C cards components apply drafts/card.json drafts/notice.json --image assets/mark.svg=drafts/mark.svg --image assets/alert.svg=drafts/alert.svg --check
git -C cards status --short
```

The preview lists two new files and two replaced ones, the compact height going
from 48 to 56, the new `actions` slot, and everything in the library that uses
each file. `git status` prints nothing. [What each part of the preview
means](../../systems/updates.md#read-the-preview).

Apply it. To be sure that you apply exactly what you previewed, add `--plan`
with the ID at the end of the preview.

```sh
systems -C cards components apply drafts/card.json drafts/notice.json --image assets/mark.svg=drafts/mark.svg --image assets/alert.svg=drafts/alert.svg --overwrite
```

## Maintainer: review the change in Git

```sh
git -C cards add .
git -C cards diff --staged --stat
git -C cards diff --staged components/card.json
git -C cards commit -q -m "Make the compact Card taller and add actions"
```

Look for changes that the description doesn't mention, and open replaced images,
as a diff doesn't show how they look. In a team, push the branch and open a pull
request here. Don't merge it until every known project passes the next step.

## Check every known project

Both projects read the library from the `cards` folder, so they already see the
branch. In a team, check the branch out where the project expects its library:
the folder beside it, or its Git submodule. Then, for each project:

```sh
screens -C orders.screens validate
screens -C shop.screens validate
screens -C orders.screens a11y orders
screens -C shop.screens a11y shop
screens -C orders.screens export -o after
screens -C shop.screens export -o after-shop
git -C orders.screens status --short
git -C shop.screens status --short
```

1. `validate` and `a11y` must report 0 errors.
2. Compare the images in `before` and `after`, and in `before-shop` and
   `after-shop`. The shop's two compact Cards are taller. Its blue and its own
   picture are the same as before. Orders shows no difference, as it only uses
   the regular size and the mark isn't drawn.
3. `git status` prints nothing, as an update never changes a project.

When every project passes, adopt it.

```sh
git -C cards switch -q main
git -C cards merge -q taller-card
```

A project with the library as a submodule adopts it when it commits the new
submodule version, so projects can move one at a time.

## Designer: use the update

In the Mac app, a project that is open shows the new library by itself. The
library is read-only there. What you change is saved in your project, and undo
only takes back your own changes, never the library's.

These do the same from the terminal: put a picture in the Card's new slot, and
change the shop's own brand color.

```sh
screens -C shop.screens add-node shop '{"id": "gift", "type": "instance", "component": "icon", "props": {"file": "assets/shop.png"}}' --parent featured --slot actions
screens -C shop.screens tokens set 'color.brand=#7c2d12'
git -C shop.screens status --short
git -C cards status --short
```

Only `screens/shop.json` and `tokens/shop.tokens.json` changed, both the shop's.

- **Your own picture:** set the prop on the instance, as `featured` does with
  `icon`. The path is from your project. An update never replaces it.
- **Your own token value:** define the token in your project's `tokens/`, as
  `shop.tokens.json` does. The first time, write it in the file: `tokens set`
  only changes a token that the project already has. The library's tokens that
  refer to it follow.
- **Your own component:** give it an `id` that the library doesn't have. The same
  `id` in both is a `duplicate-id` error, also when an update adds it later.
  Rename yours.

## When an update breaks a project

This one removes the compact size. The library's own Notice used it, so it
changes in the same command. Without it, the update is refused.

```sh
git -C cards switch -q -c no-compact
systems -C cards components apply drafts/breaking/card.json drafts/breaking/notice.json --check
systems -C cards components apply drafts/breaking/card.json drafts/breaking/notice.json --overwrite
screens -C orders.screens validate
screens -C shop.screens validate
```

The preview marks two changes as `breaking`. That doesn't stop it from being
applied, so the projects have to be checked. Orders passes. The shop exits with
1 and says where:

```text
error[bad-prop] screens/shop.json #featured: prop `size` must be one of regular, found "compact"
error[bad-prop] screens/shop.json #product/card: prop `size` must be one of regular, found "compact"
```

After `#` is the layer. `product/card` is the layer `card` inside the component
that `product` shows, so its fix is in `components/product.json`.

The maintainer then either keeps the size, or waits until the shop has stopped
using it. Until then, go back to the version that works:

```sh
git -C cards add .
git -C cards commit -q -m "Remove the compact Card"
git -C cards switch -q main
screens -C shop.screens validate
```

To find such a problem before Screens is involved, [check an application's
calls](../../systems/compatibility.md#application-ci) against the update.

## Check all of this at once

CI runs the same steps, with `systems` built outside this repository's
workspace, and prints the resolved values before and after the update. Run it
from the repository root, with Node 22 or later. It uses the two commands
installed above, or the ones that `SYSTEMS_BIN` and `SCREENS_BIN` name.

```sh
node --test examples/shared-library/check.test.mjs
```
