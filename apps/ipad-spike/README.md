# iPad Files test

A throwaway app for [issue 396](https://github.com/mikepaggi/Screens/issues/396): can
Screens open and save a project in a folder picked in Files? It draws one screen, adds
comments, watches for outside changes, and keeps a log to share. It is not the start of
the iPad app.

## In the simulator

```sh
rustup target add aarch64-apple-ios-sim
apps/ipad-spike/build.sh
```

The script ends by building `ScreensSpike.app` in
`target/ipad-spike/Build/Products/Release-iphonesimulator/`. The simulator doesn't
limit which files an app can reach, so only an iPad can answer the questions about
access, downloads and libraries.

## On an iPad

You need iPadOS 26 or later, and Developer Mode on (Settings > Privacy & Security).

1. Build the library, then open the project in Xcode:

   ```sh
   rustup target add aarch64-apple-ios
   apps/ipad-spike/build.sh device
   open apps/ipad-spike/ScreensSpike.xcodeproj
   ```

2. Under Signing & Capabilities, choose your team. If Xcode says the bundle identifier
   is taken, change it. Don't commit either change.
3. Connect the iPad, choose it as the destination, and run.

Use copies of projects, as the test changes them. Put `examples/starter.screens` and the
whole `examples/shared-library` folder in iCloud Drive, and a repository with a project
in a git app that shows its folders in Files.

Do these for iCloud Drive, then for the git app:

| | Do this | It works if |
| --- | --- | --- |
| 1 | Tap Choose Project Folder and open `starter.screens` | The log says OPENED, and the screen is drawn |
| 2 | Tap Add Comment | The log says SAVED, **and** the comment's text gets to `screens/home.json` on the computer, or shows as a change in the git app |
| 3 | On the computer, or by pulling in the git app, change a word in that file | The log says CHANGED OUTSIDE, and the screen changes |
| 4 | Swipe the app away in the app switcher, and open it from the Home Screen | The log says REOPEN, then OPENED |
| 5 | Turn off Coordinate file access, and repeat 1 and 2 | Compare with it on. If both work, the app needs less code |

Then, in iCloud Drive only:

| | Do this | It works if |
| --- | --- | --- |
| 6 | In Files, hold `starter.screens` and tap Remove Download, then open it in the app | The log counts files not downloaded, and says OPENED, or FAILED with a clear reason. The app must not freeze |
| 7 | Open `shared-library/shop.screens` | The log says whether its library, in the folder beside it, is available |

Tap Share Log at the end, and add the log to the issue. It has the names of folders and
screens in it, so read it first.
