# AGENTS.md

Rust desktop GUI downloader (egui/eframe) wrapping yt-dlp and ffmpeg. Windows is the primary target; the app is portable by design.

## Commands

- `cargo test` — unit tests only, inline in `src/*.rs`; fast, no network.
- `cargo test <filter>` — run one test/module, e.g. `cargo test paths::tests`.
- `cargo clippy --all-targets` — currently clean.
- `cargo run` — launch the GUI (debug build keeps a console window).
- `cargo run --bin ytdlp-check -- [url]` — headless core check. First run downloads yt-dlp; add `--download` for a real download, `--install-ffmpeg` for the ~114 MB ffmpeg zip.
- `cargo build --release` — ~2 min because of `lto` + `codegen-units = 1`; binaries land in `target\release\`.
- `pwsh -File build-release.ps1` — portable zip in `dist\`.
- `pwsh -File build-installer.ps1` — NSIS installer; needs `makensis` (`winget install --id NSIS.NSIS -e`).

No CI. The repo is not `rustfmt`-clean; avoid a whole-repo `cargo fmt` unless asked (it creates a large unrelated diff).

## Toolchain / dependencies

- Needs Rust 1.95+ (eframe 0.37 MSRV), even though `Cargo.toml` declares `rust-version = "1.80"`.
- egui/eframe are **0.37**: `eframe::App` implements `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`, not the older `update(ctx, frame)`. README mentions 0.38; `Cargo.toml` wins.
- `eframe` uses `default-features = false`; image codecs are enabled explicitly on the `image` dependency. Add a feature there before loading a new format.

## Layout

- `src/lib.rs` exposes the core modules shared by the GUI and CLI.
- `src/main.rs` — GUI entry; creates one multi-thread tokio runtime and hands it to `App`.
- `src/bin/ytdlp-check.rs` — CLI entry; calls `selftest::run`.
- `src/app.rs` (~2.6k lines) — **all** egui UI, state, and event wiring. UI changes go here.
- `src/download.rs` — `JobManager`: queue, max 3 concurrent downloads, progress parsing, cancel, move result.
- `src/info.rs`, `src/ytdlp.rs`, `src/ffmpeg.rs`, `src/jsruntime.rs`, `src/paths.rs`, `src/settings.rs`, `src/proc.rs` — core logic, tool management, paths/settings, console hiding.
- `src/jsruntime.rs` — Deno/Node/QuickJS/Bun lookup + Deno installer. yt-dlp ≥ 2025.11.12 needs a JS runtime for YouTube; `--js-runtimes` is only passed when the detected yt-dlp version is new enough.
- Keep core modules UI-free; README plans to reuse them for an Android UI.

## Conventions and gotchas

- User-facing text, comments, and docs are **Vietnamese**. Keep new strings in Vietnamese; fonts for diacritics are embedded in `assets/fonts`.
- Long work must run on the shared tokio runtime (`rt.spawn`), never block the egui thread. UI polls shared `Arc<Mutex<...>>` state and repaints every 250 ms.
- Spawn child processes with `proc::hide_console` / `proc::hide_console_async` on Windows, otherwise a console window flashes.
- New `Settings` fields need `#[serde(default)]` so existing `settings.json` files keep loading.
- Portable data dir = directory of the exe if writable, else `%APPDATA%\rust-yt-dlp-gui`. Running via `cargo run` therefore writes `settings.json`, `tools\`, and `tmp\` into `target\debug\`.
- Tool lookup order: user-configured path → app-managed `tools\` / sidecar → `PATH`. yt-dlp auto-downloads when missing; ffmpeg installs only on explicit action or `--install-ffmpeg`.
- Playlist/kênh detection must go through `info::probe` (`--flat-playlist -J`), never by matching `list=` in the URL — that misses channels, albums and profiles.
- Filename templates may contain sub-directories (`%(uploader)s/%(title)s.%(ext)s`), so produced files must be found recursively and keep their relative path when moved to the output folder.
- Version `0.1.0` is hardcoded in `Cargo.toml`, `build-release.ps1`, `build-installer.ps1`, and `installer\installer.nsi`. Bump all four.
- ffmpeg auto-install is Windows-only; other platforms must supply ffmpeg themselves.
- egui 0.37 cỡ khung panel theo vùng nội dung thực dùng: một nhãn dài không xuống dòng sẽ kéo khung panel tràn ra ngoài cửa sổ và cắt mất phần bên trái. Trong panel hẹp (Cài đặt 320px) và panel nội dung phải bật `ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap)`; nhãn cố định (tiêu đề video) dùng `.truncate()`.
