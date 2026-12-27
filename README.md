<p align="center">
  <img src="assets/icon/icon-128.png" width="96" alt="Tiny Notch icon">
</p>

<h1 align="center">Tiny Notch</h1>

<p align="center">
  A customizable Windows notch, built from scratch in Rust.<br>
  One small pill at the top of your screen for music, notifications,
  devices, drawing, files, shortcuts, a timer, and more.
</p>

<p align="center">
  <strong>⬇️ <a href="https://github.com/MohamedFetohRagab/Tiny-Notch/releases/latest/download/tiny-notch-windows.zip">Download Tiny Notch for Windows</a></strong>
</p>

## Screenshots

<!-- Real screenshots from Windows live in docs/screenshots/. -->

| Collapsed | Music | Notifications |
| --- | --- | --- |
| ![Collapsed](docs/screenshots/collapsed.png) | ![Music](docs/screenshots/music.png) | ![Notifications](docs/screenshots/notifications.png) |

| Shelf | Apps | Settings |
| --- | --- | --- |
| ![Shelf](docs/screenshots/shelf.png) | ![Apps](docs/screenshots/apps.png) | ![Settings](docs/screenshots/settings-styles.png) |

| Pen | Devices | |
| --- | --- | --- |
| ![Pen](docs/screenshots/pen.png) | ![Devices](docs/screenshots/devices.png) | |

## What it is

Tiny Notch sits flush with the top edge of the screen as a small
pill showing the clock (and a bell when you have unread
notifications). Hover it and it springs open into a panel of pages.
Move the mouse away and it collapses back. Right-click it to hide
it up into the top edge; touch the top-center edge to bring it
back. It runs in the background with only a system-tray icon —
no taskbar button, no Alt-Tab entry — and clicks outside the pill
pass straight through to whatever is underneath.

It is written in Rust with egui (no webview), with performance and
low memory use as the top priority.

## Features

- **Music** — controls whatever Windows is playing (Spotify,
  YouTube in any browser, any media app): album art that stays in
  sync with the current track, a seek bar you can click and drag,
  full-background beat bars while music plays, and clean
  Spotify/Apple-style transport buttons.
- **Notifications** — your real Windows notifications with app
  icons, a one-second peek when a new one arrives, click a card to
  open its app (WhatsApp opens WhatsApp), trash / Clear All synced
  two-way with the Windows Action Center, and an unread bell on
  the collapsed pill.
- **Devices** — connected Bluetooth devices with battery
  percentage where Windows reports it.
- **Pen** — draw directly on your screen with a transparent
  full-screen overlay: colors, thickness, a big eraser that starts
  at 100 px, right-drag to erase, Esc to exit.
- **Shelf** — a safe for files: drag files in (up to 10 MB each,
  duplicates are refused), drag them back out to any folder or app.
- **Apps** — your own shortcut grid with each program's real
  icon: add programs from your installed-apps list (searchable,
  real icons there too), then launch them with one click.
- **Timer** — countdown timer, Pomodoro (25/5 and 50/10), and a
  stopwatch with laps; the collapsed pill shows the remaining time.
- **Water** — a gentle drink-water reminder with snooze.
- **HUD peeks** — volume, brightness, Caps/Num Lock, keyboard
  language, charger and low-battery, and microphone-in-use
  indicators slide down from the notch.
- **Styles** — six looks for the whole notch: Classic Black,
  Acrylic, Glass, Midnight Blue, Light, and Sunset, plus an
  accent-color picker and adjustable panel width/height. Every
  page can be shown or hidden.
- **Idle GIF** — upload your own GIF in Settings and it plays
  in the pill when you are idle, instead of the default mascot.
- **Settings** — everything above is configurable, and settings
  persist between runs.

## Install

Run **tiny-notch-setup.exe** and click **Install**.

- Installs to `%LOCALAPPDATA%\Programs\TinyNotch` — no admin rights
- Start Menu shortcut, and an entry in Windows Settings > Apps
- Optional "Start with Windows"; launches after install
- Only one copy runs at a time; right-click the tray icon for
  Open Settings / Show-Hide / Quit

> The exe is not code-signed, so SmartScreen may warn on first run:
> **More info > Run anyway**.

Prefer portable? Just run **tiny-notch.exe** directly, no install.

## Uninstall

Windows Settings > Apps > Tiny Notch > Uninstall, or run
`uninstall.exe` in the install folder. This removes the app, its
shortcut, settings, and registry entries.

## Usage

- **Hover** the pill to open it; move away to close.
- **Right-click** the pill to hide it into the top edge; touch the
  top-center edge of the screen to reveal it.
- **Switch pages** with the icon bar at the bottom of the panel.
- **Settings** (sliders icon) controls pages, styles, sizes,
  peek duration, auto-hide, and start-with-Windows.

Settings are stored in `%APPDATA%\TinyNotch\tiny-notch.json`
(settings from the old Tony Notch name are migrated automatically).

## Privacy

Tiny Notch is local-first. It reads Windows notifications, media
sessions, and Bluetooth device state on your own machine: no
accounts, no analytics. The one exception is lyrics: with
the lyrics toggle on the music page (or Settings > Music > Show lyrics) on (default), the current song's
title, artist, album and length are sent to LRCLIB
(lrclib.net) to fetch synced lyrics. Turn it off and Tiny Notch
makes no network calls at all.

## Performance

- Single small native binary (~4.5 MB), no webview, no runtime
- Repaints on demand instead of rendering constantly
- Event-driven where Windows allows it, with light polling only
  as a fallback

## Building from source

You need a Rust toolchain and, for the embedded exe icon,
`windres` (from llvm-mingw or MinGW). On Windows:

```powershell
cargo build --release
```

This produces `target\release\tiny-notch.exe`. To build the
installer with the app embedded in it, point `TINY_NOTCH_EXE` at
the app exe first:

```powershell
$env:TINY_NOTCH_EXE = "$PWD\target\release\tiny-notch.exe"
cargo build --release --bin tiny-notch-setup
```

Cross-building from Linux works too, with the
`x86_64-pc-windows-gnu` target and llvm-mingw on your PATH:

```bash
cargo build --release --target x86_64-pc-windows-gnu
TINY_NOTCH_EXE=$PWD/target/x86_64-pc-windows-gnu/release/tiny-notch.exe \
  cargo build --release --target x86_64-pc-windows-gnu --bin tiny-notch-setup
```

If `windres` is not found the build still succeeds, just without
an embedded exe icon.

Every push also builds on GitHub Actions
(`.github/workflows/build.yml`): a Windows runner builds the app
and installer and uploads `tiny-notch-windows.zip` as a build
artifact; pushing a `v*` tag publishes it as a GitHub Release.

## Credits

- Style and motion parameters inspired by
  [Notchi](https://github.com/NiAlCa/notchi) (MIT) — the notch
  look, spring animation feel, and page layout approach. No Notchi
  code or assets are used; everything here is an original
  implementation.
- Music page layout and Glass look inspired by
  [wyspa / Ripple Island](https://github.com/DrQwerciaks/wyspa)
  (MIT); lyrics come from [LRCLIB](https://lrclib.net). No wyspa
  code or assets are used.
- Built with [egui/eframe](https://github.com/emilk/egui) and the
  official [windows](https://github.com/microsoft/windows-rs) crate.

## License

[MIT](LICENSE) © Mohamed Fetoh Ragab
