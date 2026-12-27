# Tiny Notch — Technical Audit & Refactoring Plan

Date: 27 Dec 2026 · Version audited: 1.1.0 (commit `2f3dbd8` + new icon assets)
Scope: Phase 1 (audit) + Phase 2 (plan) only. **No code was changed in this pass.**
No new product features are proposed anywhere in this document.

## 0. Verification limits (read first)

- This audit was done on Linux. The app cross-compiles for
  `x86_64-pc-windows-gnu` here, and pure logic can be unit-tested, but
  **no Windows API behavior was executed**: GSMTC media sessions,
  notification listener, Bluetooth/GATT, click-through regions, DPI,
  tray, pen overlay, and installer behavior are all verified only by
  reading code + the user's real-Windows reports. A green cross-build
  is not proof any of those work.
- Linux "preview" screenshots used during development are mocks with
  substitute fonts and mock data. They have repeatedly diverged from
  Windows rendering (v15 styles approved in preview, broken on
  Windows). They must never be treated as UI verification.
- Memory figure: ~97 MiB working set observed once on the user's PC
  (27 Dec 2026, process list). That is a single observation, not a
  profile; what portion is egui/glow, textures, fonts, or leaked
  handles is unknown. It is far above the "low tens of MB" the design
  targets and above Notchi's ~10 MB claim, so it needs real
  measurement on Windows before any optimization claim.
- Known environment confound: Next/Previous media controls and
  keyboard media keys not working is now most likely explained by
  Rusty Files running as the Windows shell replacement intercepting
  media keys (user report, 27 Dec 2026), not by Tiny Notch. The user
  switched it back to "instead of Explorer with the dock"; a restart /
  Explorer restart is still pending to confirm. Do not "fix" media
  transport again until that is confirmed.

## 1. Existing architecture

Single Rust binary crate (~11.4k lines incl. installer), edition 2021,
eframe/egui 0.31 (glow), `windows` 0.60 crate for WinRT/Win32.
Release profile: opt-level "s", thin LTO, codegen-units=1, strip,
panic=abort. App exe ~4.9 MB, installer ~8.9 MB (embeds app).

Core design decisions that are sound and should be preserved:

- **One fixed-size transparent window** for the app's whole life
  (`src/main.rs`); the pill animates inside it in the painter.
  Per-frame OS window resizing was the original collapse jank (v9).
- **Click-through** outside the pill via `WS_EX_LAYERED |
  WS_EX_TRANSPARENT` toggling from a global cursor poll plus a
  pill-shaped `SetWindowRgn` region (`win::update_click_through`).
- **Background-only presence**: `WS_EX_TOOLWINDOW` applied before
  first show, tray icon only, single-instance mutex.
- **Worker threads + channels**: media, notifications, devices,
  system events, tray, lyrics, pen overlay each run off the UI thread
  and communicate via `std::sync::mpsc`. UI never blocks on WinRT.
- **Pure-logic extraction for testability**: `src/state.rs` holds
  session ranking, art-generation tracking, layout labels, etc. as
  pure functions with unit tests — the right pattern, worth extending.
- **Non-Windows stubs** in `win.rs` (lines ~9–34) let the crate
  compile/check on Linux, which is how all development verification
  happens.
- **Disabled-page gating** (v1.1.0): central `peek_allowed()` gate in
  `app.rs:276` inside `set_peek()`; disabling a page stops its
  peeks/reminders/sounds and (timer) stops running state. Correct
  direction; see finding R-4 for the remaining audit surface.

### Module map

| File | Lines | Responsibility |
|---|---|---|
| `src/win.rs` | 2636 | ALL Windows integration: window styles/click-through/hit-test, GSMTC media thread, notification listener thread, Bluetooth/device enumeration (SetupAPI + WinRT + GATT), system poll (volume/brightness/power/mic/caps/language), tray, shell launch, installed-apps scan, file pickers, OLE drag, startup registry, clock/locale |
| `src/app.rs` | 1701 | `NotchApp`: state, spring animation, peek system + gating, page dispatch, nav, collapsed pill, pill outline/shoulder mesh drawing, texture decode/cache, config load/save triggers |
| `src/pen_overlay.rs` | 873 | Full-screen layered Win32 drawing overlay (own thread/wndproc) |
| `src/bin/tiny-notch-setup.rs` | 752 | Installer/uninstaller wizard; embeds app exe via `TINY_NOTCH_EXE` |
| `src/pages/music.rs` | 608 | Music page UI, seek bar, lyrics display/toggle |
| `src/pages/timer.rs` | 524 | Timer/Pomodoro/stopwatch state + UI |
| `src/state.rs` | 376 | Shared state types + pure logic (session score, art tracker, layout label) + tests |
| `src/lyrics.rs` | 344 | LRCLIB fetch (WinRT Http), LRC parsing, cache |
| `src/pages/settings.rs` | 332 | Settings UI |
| `src/pages/notifications.rs` | 299 | Notification cards UI + click routing |
| `src/pages/shortcuts.rs` | 285 | Apps page + installed-apps picker |
| `src/pages/shelf.rs` | 272 | Shelf drag/drop tiles |
| `src/theme.rs` | 251 | Styles/palettes, size constants |
| `src/config.rs` | 243 | Config struct, load/migrate/clamp/save |
| `src/icons_data.rs` + `icons.rs` | 270 | Embedded icon geometry + drawing |
| `src/idle_gif.rs` | 123 | Idle GIF decode/playback, size/frame caps |
| `src/arabic.rs` | 93 | Arabic reshaping/bidi for notifications |
| `src/fonts.rs` | 66 | Font installation |
| `build.rs` | 176 | windres icon/version embedding; llvm-mingw libgcc search-path + static libunwind workarounds |
| `.github/workflows/build.yml` | — | Ubuntu cross-compile, package zip, release on `v*` tags |

Dependency flow: `main → app → {pages, win, config, theme, state,
lyrics, idle_gif}`; `win → state` (types only); pages receive state
snapshots + command channels. No cycles of consequence. The coupling
problem is not cycles, it is **concentration**: `win.rs` and `app.rs`
together are 38% of the codebase and each mixes many unrelated
responsibilities.

## 2. Findings

Priority: Critical / High / Medium / Low.
Status: **Verified** = confirmed by reading code or observed failure.
**Potential** = plausible risk, needs Windows testing/measurement.

### Architecture

**A-1. `src/win.rs` is a 2,636-line god module.** — High, Verified.
Window management, media, notifications, Bluetooth (three enumeration
routes), system polling, tray, shell, pickers, drag-drop, registry,
and locale all live in one file behind one flat `pub fn` surface.
Every change risks neighbouring features — this has already happened
repeatedly (v13 notification death after a seek fix; trash button
shadowed by card click overlay). Split along the existing thread
boundaries, which are already clean seams:
`platform/windows/{window,media,notifications,devices,system,tray,shell}.rs`
with the non-Windows stub surface preserved per module. Mechanical
move first, zero behavior change, one module per commit.

**A-2. `src/app.rs` mixes state, animation, peeks, drawing, textures.**
— Medium, Verified. `NotchApp` (1701 lines) owns spring animation,
peek lifecycle, page dispatch, nav rendering, pill mesh geometry,
album-art decode/cache, and config persistence triggers. Extract in
order of isolation: `app/peeks.rs` (Peek enum + gating + lifecycle),
`app/animation.rs` (Spring), `app/pill.rs` (outline/shoulder/draw),
then texture cache. Do not attempt a grand `app/` restructure in one
pass; the regression history argues for small moves.

**A-3. No service layer — pages talk to channels directly.** — Low,
Verified. Acceptable at this size; the mpsc contracts in `state.rs`
are explicit. Introducing service traits now would be abstraction for
its own sake. Revisit only if A-1 split exposes duplicated
thread-management code.

### Reliability / correctness

**R-1. Config save silently discards all errors and is not atomic.**
— High, Verified. `config.rs` `save()`: `let _ = create_dir_all`,
`if let Ok(s) = to_string_pretty`, `let _ = fs::write`. A failed or
interrupted write (crash, shutdown, disk full) can truncate
`tiny-notch.json`; next load falls back to defaults and the user
loses every setting with no signal. Fix: write to temp file in same
directory + rename (atomic on same volume), return `Result`, log
failure once. Keep last-known-good: on parse failure at load, rename
the bad file aside instead of silently defaulting over it.

**R-2. 149 `let _ =` discards; no logging anywhere.** — High,
Verified. There is no `log`/`eprintln` in the app at all. When
something fails on the user's PC (notifications dead in v13, devices
missing for many versions), diagnosis required guessing and
screenshot round-trips. Add a tiny file logger (own ~50-line module,
no new dependency needed; or `log`+`simplelog` if preferred) writing
to `%APPDATA%\TinyNotch\log.txt` with rotation cap, severity levels,
and no sensitive content (no notification text, no file paths beyond
app names). Then convert the meaningful `let _ =` sites (COM calls,
registry, file ops) to logged failures. This is the single highest
leverage reliability change: every future bug report gets evidence.

**R-3. `panic = "abort"` + one production `unwrap()`.** — Medium,
Verified. `win.rs:814` `listener.as_ref().unwrap()` in the
notification thread: if it ever fires, abort kills the whole app,
not just the thread. Audit that site (make it a logged early-return)
and keep abort only if startup panics are truly impossible; the two
`expect("embedded app icon")` are compile-time-embedded assets and
are fine.

**R-4. Disabled-page gating needs a completeness audit.** — Medium,
Potential. v1.1.0 gates peeks centrally and stops the timer, but
worker threads keep running for disabled pages (media/notifications/
devices polling continues; only display is gated). That wastes CPU
and can still mutate state (e.g. notification dismiss sync) for a
page the user turned off. Decide per worker: pause polling when its
page is disabled (needs a config-change signal into threads), or
document why it must keep running (bell count is already hidden, so
notifications polling while disabled serves nothing visible).

**R-5. Thread shutdown is implicit.** — Medium, Potential. Workers
loop on `recv_timeout` and die with the process; tray Quit presumably
exits the process. COM apartment cleanup, tray icon removal, and
overlay teardown on exit are not obviously ordered. On Windows,
verify: quit leaves no ghost tray icon, no orphan overlay window,
config flushed. Then make shutdown explicit where it isn't.

**R-6. Media session robustness.** — Medium, Potential (needs
Windows). Session ranking was rewritten in v1.1.0 (playing > paused,
no AUMID dedupe, cap 10, same ordered list for display/art/commands).
Anghami/local-player visibility and Next/Previous are still
unconfirmed on the user's PC, confounded by the Rusty Files shell
issue (§0). No further media changes until the shell question is
settled and a clean test exists; then verify against: browser
(YouTube), Spotify, Anghami, a local file player.

### Performance

**P-1. ~97 MiB RAM is unprofiled.** — High, Verified observation,
cause Potential. Likely contributors: egui/glow + font atlas,
album-art textures, idle GIF frames (capped 120 frames ≤96×96),
icon textures per shortcut/notification app (cached per path —
unbounded cache growth?), shelf thumbnails. Measure on Windows with
a proper tool (VMMap / Process Explorer private bytes over time,
idle vs expanded vs after hours). Check caches for unbounded growth
first: app-icon cache, notification icon cache, lyrics cache.
Set a budget (e.g. ≤40 MiB idle) and track it per release.

**P-2. Polling cadences.** — Medium, Verified. System poll 120 ms
(language HUD responsiveness), notifications 1.2 s fallback poll +
event, devices 2.5 s while page visible, cursor poll for
click-through, repaint timers at 50/80/150 ms in `app.rs`. Each is
individually justified in comments; collectively they decide idle
CPU. Audit: does anything repaint/poll at full rate while collapsed
and idle? The collapsed pill should cost ~0 CPU between clock-minute
changes and peek events. Measure idle CPU on Windows before and
after any cadence change; do not slow the language HUD back down
(user explicitly complained about lag).

**P-3. Per-frame allocations in UI.** — Low, Potential. 58 `.clone()`
sites; string formatting for clock/times/labels per frame is normal
for egui at this scale. Only chase if P-1/P-2 measurement points
here. Arabic reshaping of notification text should be cached per
notification id if it currently runs per frame — verify.

### Windows compatibility

**W-1. Primary monitor only, by construction.** — Medium, Verified.
`screen_width()` = `GetSystemMetrics(SM_CXSCREEN)` (primary display),
window positioned once at startup in `main.rs`; pen overlay same.
No handling of: resolution change, DPI change, monitor
connect/disconnect, taskbar auto-hide edge cases, fullscreen apps
(notch always-on-top over fullscreen games/video is untested).
Minimum fix without new features: listen for display-change and
re-center/re-clamp; use work-area/monitor-info APIs instead of raw
screen metrics. Multi-monitor *choice* would be a feature — out of
scope; robustness on the primary monitor is not.

**W-2. DPI handling is a single scale factor read at startup.**
— Medium, Potential. `dpi_scale()` read once; moving between
monitors with different scaling or changing Windows scaling while
running likely misaligns pill/click-through region. Verify on
Windows; fix by recomputing on `WM_DPICHANGED` if confirmed.

**W-3. Glass/Acrylic are approximations, by necessity.** — Low,
Verified. DWM backdrop (Mica/Acrylic) cannot work on the layered
click-through window (paints over the whole window rect — v15/v16
root cause). Current solid/tinted palettes are the correct
trade-off; document in README so it isn't re-attempted. Do not
reintroduce `set_acrylic` paths without a window-architecture change.

### Security / privacy

**S-1. Lyrics is the only network feature; keep it that way and
visible.** — Low, Verified. LRCLIB requests send title/artist/album/
duration when `show_lyrics` is on (default on, user request);
off = no requests; README discloses this. Ensure log file (R-2)
never records lyrics queries or notification content. External
response parsing (LRC) is hand-rolled — fuzz-ish review of
`lyrics.rs` parser bounds is cheap insurance.

**S-2. Shortcut launching / shelf drag use user-chosen paths.**
— Low, Verified. `launch_program` via ShellExecute on paths the user
picked; shelf copies capped at 10 MB/file into `%TEMP%`. No
credential storage, no telemetry. Dependency surface is small
(eframe, serde, image, arabic_reshaper, unicode-bidi, windows);
run `cargo audit` in CI (see T-2).

**S-3. Installer writes registry + Start Menu, per-user, no admin.**
— Low, Verified. Correct scope. Uninstall removes app/shortcut/
settings/registry/Run key and self-deletes. Verify uninstall leaves
nothing behind on a clean Windows VM, including legacy TonyNotch
paths it claims to clean.

### Testing / CI

**T-1. Tests exist but cannot run in CI.** — High, Verified. ~25 unit
tests (state, config, arabic, lyrics, idle_gif, pages) but CI only
cross-compiles; the Windows test binary can't execute on Ubuntu, and
`cargo test` on Linux fails via winit. So tests are effectively
run-by-hand-extracted logic checks. Fix options, in order:
(a) extract pure logic so `cargo test --lib` runs on Linux (needs a
lib target split — moderate), or (b) add a `windows-latest` CI job
that runs `cargo test` + `cargo clippy` natively (build there failed
for *release packaging* reasons — MSVC/gnu linking — but test/clippy
may still work; verify, don't assume). Also add `cargo fmt --check`
and clippy to the existing Ubuntu job today; both run fine
cross-platform.

**T-2. CI has no fmt/clippy/audit gates and no artifact verification.**
— Medium, Verified. The libunwind.dll incident (v1.0.0/v1.0.1 setup
exes failing on the user's PC) happened because CI success was
trusted without inspecting the artifact. Add a CI step that fails if
either exe imports a non-system DLL (objdump import check — the
manual check now done by hand), plus `cargo audit`. Keep the pinned
llvm-mingw + static-unwind flags in `.cargo/config.toml`/`build.rs`
exactly as they are; they are load-bearing and were earned through
three failed releases.

**T-3. Push completeness is manual and already failed once.**
— Medium, Verified. v1.1.0 CI failed because `src/pages/timer.rs`
was missed from a 16-file manual push list while `app.rs` referenced
its new method. Process fix, not code: push via git from a clone
(single commit, whole tree) instead of per-file API uploads wherever
possible; if per-file upload is unavoidable, diff local tree vs repo
tree before tagging a release. A release tag must only be created
after main CI is green on the exact commit being tagged.

### Documentation

**D-1.** README/CHANGELOG are current and honest (including lyrics
privacy and glass limitation). Module-level docs are thin inside
`win.rs`/`app.rs`; the A-1/A-2 splits are the moment to add them.
This AUDIT.md should be updated or deleted as findings close —
a stale audit is worse than none.

## 3. Refactoring plan (prioritized)

No new features. Each step: small, independently verifiable,
regression-checked against the feature list in §4. Windows-affecting
steps are not "done" until tested on the user's Windows.

### Stage 1 — Critical stability (do first)
1. R-2: file logger + convert meaningful `let _ =` to logged errors.
2. R-1: atomic config save + corrupt-config preservation + Result.
3. R-3: remove `win.rs:814` unwrap; audit remaining panic paths.
4. T-2: CI import-check (no non-system DLLs) + fmt/clippy gates.
5. T-3: adopt whole-tree push + tag-only-after-green-main rule.

### Stage 2 — Architecture (mechanical moves, zero behavior change)
6. A-1: split `win.rs` → `platform/windows/{window,media,
   notifications,devices,system,tray,shell}.rs`, one module per
   commit, stub surface preserved, build+clippy after each.
7. A-2: extract `app/peeks.rs`, `app/animation.rs`, `app/pill.rs`.

### Stage 3 — Performance (measure first)
8. P-1: profile RAM/CPU idle vs expanded on Windows; bound caches;
   set and record a budget.
9. P-2: idle repaint/poll audit; fix only what measurement indicts.
10. R-4: pause workers for disabled pages (or document why not).

### Stage 4 — Windows robustness
11. W-1/W-2: display-change/DPI-change repositioning; fullscreen
    behavior verified and documented.
12. R-5: explicit shutdown ordering (tray icon, overlay, config).
13. R-6: media verification matrix after Rusty Files shell question
    is settled; fix only reproduced failures.

### Stage 5 — Testing / CI / docs
14. T-1: make tests run in CI (lib split or windows-latest test job).
15. S-1: lyrics parser bounds review; `cargo audit` in CI.
16. D-1: module docs during splits; update this audit as items close.

Explicitly **not** planned: new pages/features, multi-monitor
selection, DWM backdrop retry, Electron/WebView, service-trait
abstraction layer, whole-project rewrite.

## 4. Regression checklist (every stage)

Notifications peek/list/bell/sync/trash/click-to-open · music
display/art correction/seek instant response/play-pause/next-prev ·
click-through outside pill · collapse/expand animation · clock
centering/format · devices + battery · auto-hide default off ·
right-click retract · no text selection · no taskbar/Alt-Tab ·
pen overlay + eraser sizes · shelf dedupe/drag-out · apps icons/
picker · timer/water disabled-page silence · language HUD (no
`0000`, no lag) · installer wizard + uninstall cleanliness ·
config migration from TonyNotch-era settings · release artifact
import check (no `libunwind.dll`).

## 5. Top priorities, in one breath

Logging (R-2) and atomic config (R-1) first — they turn every future
bug from guesswork into evidence and stop silent settings loss.
CI gates (T-2/T-3) next so a broken or incomplete push can never
reach a release again. Then the `win.rs` split (A-1) to stop
neighbour-feature regressions. Performance work (P-1) starts with
measurement on Windows, not assumptions — ~97 MiB is a symptom to
profile, not a number to optimize blind.

## Addendum (27 Dec 2026): UI/UX polish brief
Senior UI/UX redesign/polish of all existing styles/components: Acrylic/Glass transparency/blur/borders/shadows refined; visual consistency (colors, typography, spacing, radii, icons, alignment); depth/layering subtle; animations smooth; every UI state polished; premium native Windows finish. Rules: no new/removed features, every component/screen, preserve identity, avoid generic AI design/excessive gradients, respect transparency/DPI/performance, reusable design tokens. Inspect first, then implement and verify. Note: real backdrop blur is not possible on the layered click-through window (DWM paints whole window) - glass remains tinted approximation unless window architecture changes; previews are Linux mocks, Windows test decides.


## Stage 1 status (27 Dec 2026)
Implemented locally, not pushed, awaiting preview approval + Windows test: R-2 logger, R-1 atomic config + corrupt preservation, R-3 unwrap removed, T-2 CI fmt/clippy/import gates prepared in workflow file (user must upload workflow - connector lacks workflows permission), UI design tokens + palette/rim/shadow/animation polish. `cargo fmt --all` applied (whole tree now fmt-clean; expect a large formatting diff on push). Clippy runs with pre-existing warning backlog (~33) not yet denied.

## Final engineering report (27 Dec 2026, Stages 2-5)
Architecture: win.rs (2,914 lines) split mechanically into src/win/{window,media,notifications,devices,system,tray,shell,common}.rs; app.rs peeks/animation/pill extracted to src/app/. Zero intended behavior change in splits; build+clippy after each.
Performance: collapsed idle repaint 50ms -> 1s clock tick (cursor watcher + event wake), caches bounded (notification icons 32, app icons 64, logo bytes 32, texture size caps), disabled pages pause UI-side work + system volume/battery polling. RAM/CPU improvement by construction, NOT measured - ~97MiB still needs Windows profiling.
Windows: WM_DISPLAYCHANGE/WM_DPICHANGED + metrics fallback recenter primary monitor; config flush on quit/exit. Primary-monitor only by design.
UI/UX: design tokens extended, shared surface/interaction/focus/slider helpers, all pages/styles/states polished, glass/acrylic refined tint (real backdrop blur impossible on layered click-through window).
Testing: +20 unit tests (45 repo-wide), lyrics parser hardened, Arabic multiline bug fixed, clippy backlog cleared to zero (-D warnings passes windows-gnu all-targets), CI windows-latest test job (continue-on-error until first green) + cargo audit prepared in workflow (user uploads workflow file).
Remaining debt: Windows-only verification (hover wake latency, display recenter, Anghami/Next-Previous after Rusty Files shell restart, RAM profile), workflow upload by user, first CI run may surface audit advisories/native test linking.
