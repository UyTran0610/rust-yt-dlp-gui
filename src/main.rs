//! Rust yt-dlp GUI — ứng dụng desktop tải video/audio bằng yt-dlp.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rust_yt_dlp_gui::{app, paths};

fn main() -> eframe::Result {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Không tạo được tokio runtime");
    let rt = std::sync::Arc::new(rt);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(paths::APP_TITLE)
            .with_inner_size([980.0, 720.0])
            .with_min_inner_size([700.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        paths::APP_NAME,
        native_options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, rt)))),
    )
}
