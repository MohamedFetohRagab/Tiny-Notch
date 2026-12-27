<p align="center">
  <img src="assets/icon/icon-128.png" width="96" alt="Brim icon">
</p>

<h1 align="center">Brim</h1>

<p align="center"><strong>Everything at the top edge.</strong></p>

<p align="center">
  A customizable Windows notch, built from scratch in Rust.<br>
  One small pill at the top of your screen for music, notifications,
  devices, drawing, files, shortcuts, a timer, and more.
</p>

<p align="center">
  <strong>⬇️ <a href="https://github.com/MohamedFetohRagab/Tiny-Notch/releases/latest/download/tiny-notch-windows.zip">Download Brim for Windows</a></strong>
</p>

> **Note on file names:** Brim is the product name. For upgrade and
> settings compatibility, the current release still ships as
> `tiny-notch-windows.zip` containing `tiny-notch-setup.exe` and
> `tiny-notch.exe`, and installs under the existing `TinyNotch`
> folders. Those are technical names only — the app itself is Brim.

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

Brim sits flush with the top edge of the screen as a small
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
  page can be shown or hidden. Glass/Acrylic are tinted,
  translucent-looking palettes, not real backdrop blur: Windows'
  DWM blur (Mica/Acrylic) paints over the whole transparent,
  click-through window rectangle instead of just the pill, so it
  cannot be used here without changing the window architecture.
- **Idle GIF** — upload your own GIF in Settings and it plays
  in the pill when you are idle, instead of the default mascot.
- **Settings** — everything above is configurable, and settings
  persist between runs.

## Install

Download Brim above, unzip it, run **tiny-notch-setup.exe**
(the Brim installer), and click **Install**.

- Installs to `%LOCALAPPDATA%\Programs\TinyNotch` — no admin rights
- Start Menu shortcut, and an entry in Windows Settings > Apps
- Optional "Start with Windows"; launches after install
- Only one copy runs at a time; right-click the tray icon for
  Open Settings / Show-Hide / Quit

> The exe is not code-signed, so SmartScreen may warn on first run:
> **More info > Run anyway**.

Prefer portable? Just run **tiny-notch.exe** (Brim itself) directly,
no install.

## Uninstall

Windows Settings > Apps > Brim > Uninstall, or run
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
(settings from earlier names are migrated automatically).

## Privacy

Brim is local-first. It reads Windows notifications, media
sessions, and Bluetooth device state on your own machine: no
accounts, no analytics, and no network calls at all.

## Troubleshooting

Brim keeps a small log at `%APPDATA%\TinyNotch\log.txt`
(rotated to `log.old.txt` past 256 KiB). It records operational
facts only — startup, config save/load failures, worker and
registry errors, panics — never notification text or file paths you picked. If something misbehaves,
check the log first and include the relevant lines in a bug
report.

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

This produces `target\release\tiny-notch.exe` (the Brim binary;
the crate/binary name is kept for compatibility). To build the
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
(`.github/workflows/build.yml`). The release packages are
cross-compiled from Linux with llvm-mingw (mirroring the local
verified build), gated by `cargo fmt --check`, clippy on the
Windows target, `cargo audit`, and a check that neither exe
imports a non-system DLL; the result is uploaded as
`tiny-notch-windows.zip`, and pushing a `v*` tag publishes it as
a GitHub Release. Unit tests cannot run on Linux (winit has no
supported platform with this feature set), so a separate
`windows-latest` job runs `cargo test` and clippy natively; it
is advisory (`continue-on-error`) until its first green run
proves native test linking works, since release packaging on a
Windows runner failed before.

### Source layout

- `src/win/` — all Windows integration, split by responsibility:
  `window` (click-through, DPI), `media` (GSMTC sessions),
  `notifications`, `devices` (Bluetooth), `system` (HUD peeks
  poll), `tray`, `shell` (launch, installed apps, pickers),
  `common` (shared helpers). Non-Windows builds get inert stubs
  so `cargo check` works on Linux.
- `src/app.rs` + `src/app/` — the notch itself: `animation`
  (spring), `peeks` (peek/HUD types and gating), `pill`
  (outline/shoulder drawing).
- `src/pages/` — one file per page (music, notifications,
  devices, pen, shelf, shortcuts, timer, water, settings).
- `src/state.rs`, `src/config.rs`, `src/theme.rs` — shared
  state/pure logic, settings, styles/design tokens.
- `src/arabic.rs`
  (reshaping/bidi), `src/idle_gif.rs`, `src/log.rs` (file
  logger), `src/pen_overlay.rs`, `src/bin/tiny-notch-setup.rs`
  (installer/uninstaller).

## Credits

- Style and motion parameters inspired by
  [Notchi](https://github.com/NiAlCa/notchi) (MIT) — the notch
  look, spring animation feel, and page layout approach. No Notchi
  code or assets are used; everything here is an original
  implementation.
- Music page layout and Glass look inspired by
  [wyspa / Ripple Island](https://github.com/DrQwerciaks/wyspa)
  (MIT). No wyspa
  code or assets are used.
- Built with [egui/eframe](https://github.com/emilk/egui) and the
  official [windows](https://github.com/microsoft/windows-rs) crate.

## License

[MIT](LICENSE) © Mohamed Fetoh Ragab
