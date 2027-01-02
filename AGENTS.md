# AGENTS.md

Portable Windows-first desktop downloader (`egui`/`eframe`) wrapping `yt-dlp` and `ffmpeg`. Core modules stay UI-free for CLI sharing and planned Android reuse. User-facing text is bilingual (Vietnamese/English; most static strings centralized in `src/i18n.rs`, enum/status labels next to their types); comments are **Vietnamese**; `README.md` is English (`README.VI.md` is the Vietnamese translation).

## Project Map

- `src/lib.rs` — exports all crate modules (`download`, `selftest`, `info`, etc. are UI-free core modules shared by GUI and CLI; `app` and `clipboard` depend on `egui`, `thumb` partially depends on `egui`, `window` on `eframe`).
- `src/main.rs` — GUI entry; creates a multi-thread tokio runtime (`rt`) for `App`.
- `src/bin/ytdlp-check.rs` — headless CLI check calling `selftest::run` (custom tool paths from settings run only with `--allow-custom-tools`).
- `src/selftest.rs` — headless core/metadata/download self-test (`selftest::run`).
- `src/app.rs` — main `egui` UI, state, and event wiring; submodules in `src/app/` (`cards`: video/download card list, `history_panel`: downloaded-history panel, `settings_ui`: settings panel).
- `src/clipboard.rs` — system clipboard (`arboard`) and `egui::TextEdit` cursor/selection helpers.
- `src/download.rs` — `JobManager` queue, progress, cancel, output move.
- `src/history.rs` — UI-free history of finished downloads (`history.json`), shown in the left panel.
- `src/tools.rs` — UI-free tool status, install and update logic.
- `src/urls.rs` — UI-free parsing of pasted/imported URLs, playlist detection, range selection.
- `src/thumb.rs` — thumbnail download/cache (external URLs; blocks private/local addresses); partially depends on `egui` (`egui::Context` for image eviction/repaint).
- `src/window.rs` — native window centering and title-bar theme (Windows).
- `src/i18n.rs` — UI-free VI/EN interface language (`Lang`, `Strings`): most static strings live here (in the `VI`/`EN` `Strings` consts, parameterized ones as `Lang` methods); enum/status labels live next to their types in `settings.rs`/`download.rs`/`tools.rs`/`urls.rs`/`history.rs`/`info.rs`. Every user-facing string must exist in both languages.
- `src/{info,ytdlp,ffmpeg,jsruntime,paths,settings,proc}.rs` — probing, tool/JS-runtime management, paths/settings, Windows console hiding.

## Comment Rules

- Comment **why**, not **what**, and only when it matters: implicit rules, behavioral contracts, Windows/yt-dlp/ffmpeg gotchas, units.
- No restating code or names, no line-by-line comments, no stale comments.
- Write short Vietnamese comments.

## Working on the Project

- **Verify:** `cargo test` (offline unit tests), `cargo clippy --all-targets`, `cargo run` (GUI), `cargo run --bin ytdlp-check -- [url]` (CLI).
- **Toolchain & `eframe` 0.37:** Requires Rust 1.95+ (`rust-version` in `Cargo.toml`). `eframe::App` uses `fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame)`, not `update`.
- **Formatting & CI:** CI runs clippy and tests on push/PR; `cargo fmt --check` is report-only, so avoid whole-repo `cargo fmt` (repo is not `rustfmt`-clean).
- **Runtime & Windows:** Run async work on `rt.spawn` (`tokio::spawn` inside existing tasks or `JobManager::new_current` in `selftest`) with `Arc<Mutex<_>>` state; spawn Windows child processes via `proc::hide_console` / `hide_console_async` (currently `history::open_file` launches `explorer` directly without it).
- **Portable data:** `settings.json`, `history.json`, `download-archive.txt`, `tools\`, and `tmp\` live beside the exe (`target\debug\` under `cargo run`) if writable, else `%APPDATA%\rust-yt-dlp-gui`. When `output_dir` is on a different volume from the app, temp/resume and `recovered\` files live under `<output_dir>\.yt-dlp-gui-tmp\` (falling back to `tmp\` if unwritable). Failed/incomplete `resume-*` folders expire after 7 days; `recovered\` files expire after 30 days.