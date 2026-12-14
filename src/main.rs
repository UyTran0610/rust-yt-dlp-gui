//! Rust yt-dlp GUI — ứng dụng desktop tải video/audio bằng yt-dlp.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rust_yt_dlp_gui::{app, paths};

/// Icon cửa sổ lấy từ entry PNG lớn nhất trong `assets/icon.ico`.
/// Parse hỏng thì trả icon mặc định, lúc đó Windows dùng icon nhúng trong exe.
fn app_icon() -> egui::IconData {
    const ICO: &[u8] = include_bytes!("../assets/icon.ico");
    if ICO.len() < 6 {
        return egui::IconData::default();
    }
    let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
    if ICO.len() < 6 + 16 * count {
        return egui::IconData::default();
    }
    let mut best: Option<&[u8]> = None;
    let mut best_area = 0u32;
    for i in 0..count {
        let e = &ICO[6 + 16 * i..6 + 16 * (i + 1)];
        let w = if e[0] == 0 { 256 } else { u32::from(e[0]) };
        let h = if e[1] == 0 { 256 } else { u32::from(e[1]) };
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        if w * h > best_area {
            if let Some(png) = ICO.get(off..off + size) {
                best = Some(png);
                best_area = w * h;
            }
        }
    }
    best.and_then(|png| eframe::icon_data::from_png_bytes(png).ok())
        .unwrap_or_default()
}

fn main() -> eframe::Result {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Không tạo được tokio runtime");
    let rt = std::sync::Arc::new(rt);

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rust yt-dlp GUI")
            .with_icon(app_icon())
            .with_inner_size([980.0, 720.0])
            .with_min_inner_size([700.0, 520.0]),
        // Vị trí cuối cùng do `window::setup` chỉnh theo vùng làm việc.
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        paths::APP_NAME,
        native_options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, rt)))),
    )
}