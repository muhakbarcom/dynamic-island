# Dynamic Island for Windows

**English** · [Bahasa Indonesia](README.id.md)

A free, open-source Dynamic Island for Windows. It shows your Windows notifications in a small notch-style island at the top of the screen, instead of the built-in banner in the corner. One portable exe of about 400 KB, no installer, built with Rust.

**[Download for Windows](https://github.com/muhakbarcom/dynamic-island/releases/latest/download/dynamic-island.exe)** · [Website](https://muhakbarcom.github.io/dynamic-island/)

![A Windows notification shown in a dynamic island at the top of the screen](docs/notif.png)

## Features

- **Windows notifications in the island**, with the app's icon. Click one to open its app, hover to read more.
- **Media controls**: see the song or video that is playing, then pause, play, or skip it.
- **Clock, date, and battery** when you hover the top edge of the screen.
- **Follows Focus Assist**: the island stays quiet when Windows does.
- **Leaves your Windows settings alone**: the built-in notification banner is only moved off screen, and comes back when you close the island.
- **Private**: notifications are only displayed, never saved or sent anywhere.

![The dynamic island panel with the clock, battery, and media controls](docs/panel.png)

Tested on 64-bit Windows 10 in English. Not tested on Windows 11.

## Install Dynamic Island on Windows

1. Download `dynamic-island.exe` from the [website](https://muhakbarcom.github.io/dynamic-island/) or from Releases, and put it in its own folder. Your choices are saved in a `data` folder next to it.
2. Run it. The file is not signed yet, so Windows may show a SmartScreen warning. Choose **More info**, then **Run anyway**.

## Usage

- Rest the cursor on the very top edge of the main screen, in the middle: the island opens with the time, the date, the battery (if the PC has one), and the song or video that is playing or paused.
- Buttons next to the song: play/pause and next. A dimmed button means the player does not support it.
- Click a notification: opens its app, or switches to its window if it is already open. The notification also leaves the action center. This opens the app, not a specific chat or page.
- Hover a notification: shows more of its text and keeps it there. Otherwise it leaves after 5 seconds.
- Right-click the island, or click its tray icon: the menu, including closing the app.
- **Start with Windows** in that menu is off at first. If you move the exe, turn it on again from the new place.

## The Windows banner

No Windows setting is changed. The banner returns by itself when the island closes, or with the next notification if the island crashes. To keep the banner, right-click and untick **Hide the Windows banner**. The choice is saved in the `data` folder next to the exe.

- Buttons on the banner (Reply, Answer) are hidden with it, because the island does not have them yet.
- Only Windows in English is recognized. In other languages the banner stays visible.
- If access to notifications is turned off, the banner shows again.

## Focus Assist

While Focus Assist is on, the island shows no notifications. What Windows still lets through, such as alarms or priority apps, appears as a normal banner. Anything missed waits in the action center and is not shown again. The panel with the clock and the song still opens.

Windows has no official way to ask for this state, so the island reads it from Windows' internal state. If it can't be read, notifications appear as usual.

## Permission

Windows must allow apps to read notifications: Settings > Privacy > Notifications. If access is denied, the island says so, and its right-click menu gets a **Notification access** item. Notifications are only displayed, never saved or sent anywhere.

## Build from source

Needs [Rust](https://rustup.rs) with the MSVC toolchain.

```
cargo test
cargo test -- --ignored   # reads the notifications on this PC, prints only how many
cargo build --release
```

The result is `target/release/dynamic-island.exe`.

## Release

Raise `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, commit, then push a tag with the same version, such as `v0.1.0`. GitHub Actions runs the tests, builds the exe, and publishes it.

## Code

- `docs/`: the website, served by GitHub Pages. English at the top, Indonesian in `docs/id/`.
- `src/island.rs`: what is shown and when (hover, queue, timing), plus the animation springs. Can be tested without Windows.
- `src/view.rs`: layout and sizes.
- `src/canvas.rs`: Direct2D drawing into a transparent window.
- `src/listener.rs`: reads Windows notifications as soon as their database changes, plus app icons.
- `src/open.rs`: opens the app a notification came from.
- `src/song.rs`: what is playing and its buttons, through Windows media info.
- `src/battery.rs`: battery status.
- `src/quiet.rs`: reads the Focus Assist state.
- `src/startup.rs`: start with Windows.
- `src/banner.rs`: moves the Windows banner off screen.
- `src/main.rs`: window, mouse, tray. Every notification comes in through `App::notify`.

## License

[MIT](LICENSE)
