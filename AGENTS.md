# AGENTS.md

Portable Windows-first desktop downloader (`egui`/`eframe`) wrapping `yt-dlp` and `ffmpeg`. Core modules stay UI-free for CLI sharing and planned Android reuse. User-facing text, comments, and docs are **Vietnamese**.

## Project Map

- `src/lib.rs` — exports UI-free core modules shared by GUI and CLI.
- `src/main.rs` — GUI entry; creates a multi-thread tokio runtime (`rt`) for `App`.
- `src/bin/ytdlp-check.rs` — headless CLI check (`selftest::run`).
- `src/app.rs` — all `egui` UI, state, and event wiring.
- `src/download.rs` — `JobManager` queue, progress, cancel, output move.
- `src/{info,ytdlp,ffmpeg,jsruntime,paths,settings,proc}.rs` — probing, tool/JS-runtime management, paths/settings, Windows console hiding.

## Working on the Project

- **Verify:** `cargo test` (offline unit tests), `cargo clippy --all-targets`, `cargo run` (GUI), `cargo run --bin ytdlp-check -- [url]` (CLI).
- **Toolchain & `eframe` 0.37:** Requires Rust 1.95+ (despite `Cargo.toml` declaring `1.80`). `eframe::App` uses `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`, not `update` (`README`'s `0.38` is outdated).
- **Formatting & CI:** No CI; repo is not `rustfmt`-clean, so avoid whole-repo `cargo fmt`.
- **Runtime & Windows:** Run async work on `rt.spawn` with `Arc<Mutex<_>>` state; spawn Windows child processes via `proc::hide_console` / `hide_console_async`.
- **Portable data:** `settings.json`, `tools\`, and `tmp\` live beside the exe (`target\debug\` under `cargo run`) if writable, else `%APPDATA%\rust-yt-dlp-gui`.