//! `ytdlp-check` — công cụ dòng lệnh kiểm tra phần lõi (yt-dlp, ffmpeg, metadata).
//!
//! ```text
//! ytdlp-check.exe               # kiểm tra yt-dlp + ffmpeg (tự tải yt-dlp nếu thiếu)
//! ytdlp-check.exe <url>         # kiểm tra thêm việc đọc metadata của video
//! ```

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let url = args.iter().find(|a| a.starts_with("http")).map(|s| s.as_str());
    let download = args.iter().any(|a| a == "--download");
    let install_ffmpeg = args.iter().any(|a| a == "--install-ffmpeg");
    // Mẫu tên file tuỳ chỉnh, ví dụ --template "%(uploader)s/%(title)s.%(ext)s"
    let template = args
        .iter()
        .position(|a| a == "--template")
        .and_then(|i| args.get(i + 1))
        .cloned();

    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Không tạo được tokio runtime: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = rt.block_on(rust_yt_dlp_gui::selftest::run(
        url,
        download,
        install_ffmpeg,
        template,
    )) {
        eprintln!("\nself test thất bại: {e:#}");
        std::process::exit(1);
    }
}
