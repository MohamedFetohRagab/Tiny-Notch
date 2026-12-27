# Contributing

Thanks for your interest in Tiny Notch!

- **Bug reports:** open an issue with your Windows version, what you
  expected, what happened, and a screenshot if it's visual. Check
  `%APPDATA%\TinyNotch\log.txt` first and include the relevant
  lines — the log contains operational facts only (no notification
  text, lyrics queries, or picked file paths), so it is safe to
  share.
- **Feature ideas:** open an issue first so we can talk about the
  idea before code is written.
- **Pull requests:** keep changes small and focused, and match the
  existing code style. Performance and low memory use are top
  priorities — please avoid heavy dependencies and background
  polling where an event exists.
- Tiny Notch is Windows-only; please test on a real Windows machine
  before submitting changes to Windows API code. A green Linux
  cross-build or preview screenshot is not proof Windows behavior
  works.

## Checks before pushing

```powershell
cargo fmt --all
cargo clippy --all-targets
cargo test
```

`cargo test` needs Windows: on Linux the crate does not compile
for the host target (winit has no supported platform with
eframe's feature set here), so from Linux use
`cargo check --target x86_64-pc-windows-gnu` (llvm-mingw on PATH)
and let CI run the tests. CI (`.github/workflows/build.yml`)
cross-compiles the release packages from Linux with fmt, clippy,
`cargo audit`, and a non-system-DLL import check as gates, and
runs `cargo test` + clippy natively in a `windows-latest` job.

## Where things live

- `src/win/` — Windows integration by responsibility (`window`,
  `media`, `notifications`, `devices`, `system`, `tray`,
  `shell`, `common`); keep the non-Windows stubs in
  `src/win/mod.rs` in sync with any new public function.
- `src/app.rs` + `src/app/` (`animation`, `peeks`, `pill`) — the
  notch state, spring animation, peek gating, pill drawing.
- `src/pages/` — one file per page. Pure logic belongs in
  testable helpers (see `src/state.rs`, `src/lyrics.rs`) with
  unit tests next to it.

## Ground rules learned the hard way

- **No DWM backdrop blur.** Glass/Acrylic are tinted palettes on
  purpose: Mica/Acrylic paints over the whole transparent
  click-through window, not just the pill. Do not reintroduce it
  without a window-architecture change.
- **Logging is privacy-bound.** Log operational facts and error
  codes only — never notification text, lyrics queries, or paths
  the user picked.
- **Lyrics is the only network feature.** Keep it opt-out-able,
  disclosed in the README, and treat LRCLIB responses as
  untrusted input (the parser caps sizes; keep it that way).
- **Release artifacts are verified, not trusted.** Both exes must
  import only system DLLs; CI checks this because a stray
  `libunwind.dll` import once shipped in a release.
