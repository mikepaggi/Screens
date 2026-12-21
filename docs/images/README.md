# Images for the docs

Used by the main [README](../../README.md). Regenerate them when the starter
project or the app's look changes.

## Exported screens

`home.png`, `home-lg.png` and `home-a11y.png` come from the starter project:

```sh
cargo run --release -p screens-cli -- -C examples/starter.screens export home --a11y -o screenshots
cp screenshots/home.png docs/images/home.png
cp screenshots/home@lg.png docs/images/home-lg.png
cp screenshots/home.a11y.png docs/images/home-a11y.png
```

## The app

`app.png` is the app's window in dark appearance with the starter project open:

1. Run `apps/mac/build.sh run`, with your Mac in dark appearance.
2. Press Shift-Cmd-4, then Space, and Option-click the window to leave out its shadow.
3. Save it as `docs/images/app.png`.

Update the alt text in the README if what the image shows has changed.
