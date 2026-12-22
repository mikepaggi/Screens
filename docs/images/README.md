# Images for the docs

Used by the main [README](../../README.md) and [Using the Mac app](../mac-app.md).
Regenerate them when the starter project or the app's look changes, and update
the alt text if what an image shows has changed.

## Exported screens

`home.png`, `home-lg.png` and `home-a11y.png` come from the starter project:

```sh
cargo run --release -p screens-cli -- -C examples/starter.screens export home --a11y -o screenshots
cp screenshots/home.png docs/images/home.png
cp screenshots/home@lg.png docs/images/home-lg.png
cp screenshots/home.a11y.png docs/images/home-a11y.png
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

It needs:

- [`cwebp`](https://developers.google.com/speed/webp/docs/cwebp): `brew install webp`.
- A Retina display. With several displays, the window moves to that one.
- Accessibility and Screen Recording permission for your terminal, in System
  Settings > Privacy & Security, to choose menu commands and capture the window.
- Your Mac in dark appearance for `app-breakpoints-dark.webp`: the frame labels
  follow the Mac's appearance instead of the app's.

Each shot starts a separate copy of the app, with its own preferences, on a
fresh copy of the starter project in `apps/mac/.build/docs-images`. Your
projects, settings and any open copy of Screens are left alone. The app comes
to the front each time, so leave the Mac alone while it runs.

Look at every image before committing it: they are public, so check that they
are legible and show nothing personal.
