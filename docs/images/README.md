# Images for the docs

Used by the main [README](../../README.md), [Using the Mac app](../mac-app.md) and
[Several brands in one project](../brands.md).
Regenerate them when the example projects or the app's look change, and update
the alt text if what an image shows has changed.

## Exported screens

`home.png`, `home-lg.png` and `home-a11y.png` come from the starter project:

```sh
cargo run --release -p screens-cli -- -C examples/starter.screens export home --a11y -o screenshots
cp screenshots/home.png docs/images/home.png
cp screenshots/home@lg.png docs/images/home-lg.png
cp screenshots/home.a11y.png docs/images/home-a11y.png
```

The `brand-*.png` images in [Several brands in one project](../brands.md) come
from the multi-brand example, on a computer with Inter and Georgia installed:

```sh
for brand in harbor ember; do
  cargo run --release -p screens-cli -- -C examples/multi-brand.screens render rooms -m brand=$brand -o docs/images/brand-$brand.png
  cargo run --release -p screens-cli -- -C examples/multi-brand.screens render rooms -m brand=$brand -m color-mode=dark -o docs/images/brand-$brand-dark.png
done
```

The `states-*.png` images in [the decision on screen states](../decisions/screen-states.md)
come from its examples:

```sh
node bench/screen-states/apply.mjs /tmp/states.screens
cargo run --release -p screens-cli -- -C /tmp/states.screens render rooms --scale 1 -o docs/images/states-ready.png
for state in loading empty error; do
  cargo run --release -p screens-cli -- -C /tmp/states.screens render rooms-$state --scale 1 -o docs/images/states-$state.png
done
node bench/screen-states/components.mjs /tmp/components.screens
cargo run --release -p screens-cli -- -C /tmp/components.screens render component-states --scale 1 -o docs/images/states-components.png
```

## The app

[`capture.sh`](capture.sh) builds the app and captures its window, 1280 × 800
points at 2x, in light and dark:

```sh
docs/images/capture.sh              # every shot, about a minute after the first build
docs/images/capture.sh app-checks   # only the ones named
```

| Images | What they show | How the script gets there |
| --- | --- | --- |
| `app-light.webp`, `app-dark.webp` | The starter project, as it opens | |
| `app-breakpoints-*.webp` | Every breakpoint side by side | View > Show All Breakpoints |
| `app-inspector-*.webp` | The Design tab with a card selected | Layer > Select Next in Reading Order, three times |
| `app-checks-*.webp` | The Checks tab with problems | Gives a text and a card colors that break the rules, with `screens set --force`, then View > Show Checks |
| `app-agent-*.webp` | How the app shows an agent's edit | Sends two `screens_set` calls to `screens mcp` while the app is open, as an agent's client does |
| `app-welcome-*.webp` | The window without a project | Starts the app without one |
| `app-new-project-*.webp` | What New Project finds and suggests for an app | Presses New Project and Choose Folder, for the sample app of the UI tests |

It needs:

- [`cwebp`](https://developers.google.com/speed/webp/docs/cwebp): `brew install webp`.
- A Retina display. With several displays, the window moves to that one.
- Accessibility and Screen Recording permission for your terminal, in System
  Settings > Privacy & Security, to choose menu commands, press buttons and
  capture the window.

Each shot starts a separate copy of the app, with its own preferences, on a
fresh copy of the starter project or the sample app, in
`apps/mac/.build/docs-images`. Your
projects, settings and any open copy of Screens are left alone. The app comes
to the front each time, so leave the Mac alone while it runs.

Look at every image before committing it: they are public, so check that they
are legible and show nothing personal.
