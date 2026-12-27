# Changelog

All notable changes to Tiny Notch. Versions were built and tested
iteratively on a real Windows machine.

## 1.0.0

- Lyrics feature removed completely (not provided by YouTube/Windows).
- Seek bar sync fixed: timeline position aged by LastUpdatedTime.
- Transport card/border removed; album art smaller.

- Internal module split, no behavior change: the former
  single `win.rs` is now `src/win/` (`window`, `media`,
  `notifications`, `devices`, `system`, `tray`, `shell`,
  `common`), and `app.rs` gained `src/app/` (`animation`,
  `peeks`, `pill`). Non-Windows stubs are preserved.
- Lyrics parser hardened against malformed LRCLIB responses:
  input, line, stamp, and text-length caps; absurd timestamps
  (overflow/infinite, out-of-range seconds) rejected; search
  hits and JSON body size bounded. Expanded unit tests for
  lyrics, Arabic shaping, idle GIF timing, and the logger —
  including a fix for multiline Arabic text gaining a spurious
  blank line.
- CI: new `windows-latest` job runs `cargo test` + clippy
  natively (tests cannot run on Linux; advisory until its
  first green run), and `cargo audit` now gates the Linux
  cross-compile job alongside fmt/clippy/import checks.
- File logger at `%APPDATA%\TinyNotch\log.txt` (256 KiB
  rotation, panic hook, no sensitive content): startup,
  config failures, worker/registry/tray failures are now
  recorded instead of silently discarded.
- Config save is atomic (temp file + rename) with failures
  logged; a corrupt config is preserved as
  `tiny-notch.json.bad` instead of being silently reset.
- Removed the last production `unwrap()` (notification
  listener) that could abort the whole app.
- CI gates: `cargo fmt --check`, clippy on the Windows
  target, and a non-system-DLL import check on both exes
  (the gate that would have caught libunwind.dll).
- UI polish: one design-token scale (spacing 4/8/12, radii,
  border widths, type sizes, shared danger/warning colors)
  across pages; Glass/Acrylic palettes refined (softer
  borders, coherent card alphas, brighter rim highlight on
  the pill); cards get a subtle shadow; one hover/toggle
  animation speed everywhere. No new features, no layout
  changes beyond consistency.


- Music page redesigned after the wyspa/Ripple Island design:
  square album art centered vertically, thin transport border, title with the synced-lyrics
  toggle beside it (LRCLIB, also in Settings > Music, struck
  through when off), one small artist line (no album), small-font lyrics area only while enabled, rounded art clipped overflow-hidden, the normal
  Spotify-style seek bar, transport wide under the bar.
  The right column aligns exactly with the square art box:
  title at its top edge, transport at its bottom edge.
  No volume control. Beats still run across the background.
- Disabled pages are fully gone: turning a page off in
  Settings also stops its peeks/reminders (notification
  peek and bell count, water reminder, timer finish peek
  and sound, volume and battery HUDs).
- Glass style reworked: warm translucent tint that follows
  the album colour (gradient), bright rim, soft cards.
- Local players (Anghami desktop and similar): sessions are
  now ranked (playing, then metadata, then timeline) with no
  per-app dedupe, and display/commands use the same session,
  so a stale browser session no longer hides a local player.
- Keyboard language HUD: no more "0000" flash on switch and
  no false switch when the notch itself takes foreground;
  faster polling so the HUD feels instant.

## 0.20.0

- Professional installer wizard: Welcome (what Tiny Notch is
  and why it was made), Features, Options (install location,
  start with Windows, Start Menu shortcut, launch on finish),
  progress, and Finish — with the same treatment for uninstall.
- Album art fix: browsers report the new title before their
  thumbnail stream switches, so the old one-shot fetch grabbed
  the previous song's picture and kept it. Art is now bound to
  a per-track generation, refetched on a short schedule until
  it settles, verified against the track after each fetch, and
  a corrected picture replaces the texture mid-song. The
  playing session is preferred when several apps have sessions.

## 0.19.0

- Renamed to **Tiny Notch** (exe, installer, shortcut, tray,
  settings folder). Old Tony Notch settings are migrated and
  the old install is cleaned up by the installer.
- Accent color picker is back in Settings > Appearance:
  pick a color and it applies across every style.
- Idle GIF: upload a GIF in Settings and it plays in the
  collapsed pill when idle, instead of the default mascot.
- Apps show real program icons (tiles and the installed-apps
  picker); the picker search is redesigned and closes once
  you choose an app.
- GitHub Actions workflow builds the Windows app + installer
  and publishes a release zip on version tags.

## 0.18.0

- Notification card trash fixed: the card-wide click overlay was
  swallowing the trash click, so dismissing never fired.
- Apps: Add app fixed — the installed-apps picker now actually
  opens (instantly, with a loading state while the Start Menu
  scan runs in the background).
- Shelf redesigned: no harsh bordered box, new clean vault icon,
  file-type badges on tiles.
- Water page is all English ("Drink water" / "Drink").
- Removed the diagnostic line from the Notifications page.

## 0.17.0

- Notification cards redesigned from scratch: no app-name text
  (the icon says it), title + short preview, trash at the far
  right with the sent time under it, and a much more compact card
  so more notifications fit on screen.
- Proper app icon everywhere: exe, installer, Start Menu
  shortcut, Settings > Apps entry, tray, and window.

## 0.16.0

- All six styles fixed (Acrylic/Glass are clean solid frosted
  palettes; the real Windows backdrop blur washed the transparent
  window gray, so it is no longer used).
- Album art stays in sync with the current track; transport is
  Spotify/Apple style with a big white Play circle and clean
  filled prev/next glyphs.
- Shelf: no "Drop files here" paragraph; the same file cannot be
  added twice.
- Apps: Add opens the installed-apps list directly.
- Pen: Start drawing text is crisp; eraser starts at 100 px and
  the size control adjusts the active tool, with pen and eraser
  sizes remembered separately.
- Notifications: click a card or peek to open its app.

## 0.15.0

- Notifications rewritten from scratch (event-driven listener with
  timeouts and a diagnostic line when the page is empty).
- Styles for the whole notch, Shelf page (drag files in/out,
  10 MB limit), Apps shortcuts page, bigger eraser.
- Music beats as a full-page background; roomier pages;
  smooth anti-aliased corners and shoulders.

## 0.14.0

- Notification reliability fixes; seek bar is instant and
  accurate; auto-hide off by default.

## 0.13.0

- Timer page (timer, Pomodoro, stopwatch); right-click to hide
  the notch; seamless shoulders; Spotify-style seek bar.

## 0.12.0

- "Alerts" renamed to Notifications with a new bell; accent color
  picker removed; wider transport buttons; times under the seek
  bar.

## 0.11.0

- Album art fills its box exactly; interactive seek bar; text is
  no longer selectable anywhere.

## 0.10.0

- Click-through outside the pill; peeks no longer clipped;
  connected devices and battery shown reliably.

## 0.9.0

- New fixed-window architecture with spring animation matching
  the reference feel; 12-hour clock with no AM/PM.

## 0.8.0

- Music page rebuilt; two-way notification sync with Windows;
  compact pen page with an instant eraser.

## 0.7.0

- Simple thin custom icon set.

## 0.6.0

- Truly background-only: no taskbar button; pointer cursor on
  every button; auto-hide retract/reveal.

## 0.5.0

- Notification peek shows the real app icon.

## 0.4.0

- Real app logos on notification cards; pen draws on the actual
  screen via a transparent overlay.

## 0.3.0

- Installer/uninstaller, tray icon, Arabic text shaping,
  notification cards with trash and Clear All.

## 0.2.0

- Clock centered and flush with the top edge; settings rebuilt.

## 0.1.0

- First version: clock + bell pill, hover pages (Music,
  Notifications, Devices, Pen, Water, Settings), HUD peeks.
