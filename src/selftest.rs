//! Chế độ tự kiểm tra chạy qua CLI `ytdlp-check` (không cần GUI):
//!
//! ```text
//! ytdlp-check.exe               # kiểm tra yt-dlp + ffmpeg
//! ytdlp-check.exe <url>         # kiểm tra thêm việc đọc metadata
//! ```

use anyhow::Result;
use std::sync::Arc;

use crate::download::{FormatMode, JobManager, JobStatus, ToolConfig};
use crate::i18n::Lang;
use crate::settings::{CookieSource, Settings, UpdateChannel};
use crate::{ffmpeg, info, jsruntime, paths, ytdlp};

pub async fn run(
    url: Option<&str>,
    download: bool,
    install_ffmpeg: bool,
    template: Option<String>,
) -> Result<()> {
    paths::ensure_dirs()?;
    // Giữ khoá phiên suốt lúc chạy: GUI mở sau đó sẽ thấy phiên này còn sống
    // và không xoá thư mục tạm đang tải dở (xem `clear_dead_sessions_for`).
    // Lấy khoá trước khi dọn thư mục tạm để GUI không xoá giữa chừng.
    let _session_lock = paths::SessionLock::session_only().ok();
    paths::clear_tmp_dir();
    println!("== Rust yt-dlp GUI: self test ==");
    println!("thư mục dữ liệu : {}", paths::app_data_dir().display());

    let ytdlp = ytdlp::find_existing()
        .or_else(|| paths::find_in_path(ytdlp::binary_name()))
        .unwrap_or_else(ytdlp::managed_path);
    if !ytdlp.is_file() {
        println!("yt-dlp         : chưa có, đang tải bản mới nhất…");
        let version = ytdlp::install_latest(UpdateChannel::Stable, None, Lang::Vi).await?;
        println!("yt-dlp         : đã cài phiên bản {version}");
    } else {
        println!("yt-dlp         : {}", ytdlp.display());
    }
    println!("yt-dlp version : {}", ytdlp::version(&ytdlp, Lang::Vi).await?);

    if install_ffmpeg {
        println!("ffmpeg         : đang tải bản dựng mới nhất…");
        ffmpeg::install_latest(None, Lang::Vi).await?;
        println!("ffmpeg         : đã cài vào {}", ffmpeg::managed_path().display());
    }
    match ffmpeg::find_existing().or_else(|| paths::find_in_path(ffmpeg::binary_name())) {
        Some(p) => println!("ffmpeg         : {}", p.display()),
        None => println!("ffmpeg         : chưa cài (cần cho ghép video / MP3)"),
    }

    // 3. JavaScript runtime (Deno/Node) — cần cho YouTube từ yt-dlp 2025.11.12.
    match jsruntime::resolve(crate::settings::JsRuntimeChoice::Auto) {
        Some(rt) => println!(
            "js runtime     : {} ({})",
            rt.kind.label(),
            rt.path.display()
        ),
        None => println!(
            "js runtime     : chưa có (YouTube có thể thiếu định dạng chất lượng cao)"
        ),
    }

    if let Some(url) = url {
        println!("\n-- đọc metadata: {url}");
        let opts = info::FetchOptions {
            cookie_source: CookieSource::None,
            ytdlp_version: ytdlp::version(&ytdlp, Lang::Vi).await.ok(),
            // Trần như GUI: kênh lớn không tải+parse toàn bộ JSON phẳng.
            playlist_limit: Some(500),
            ..Default::default()
        };
        match info::probe(&ytdlp, url, &opts, Lang::Vi).await {
            Ok(info::Probe::Video(mi)) => {
                println!("loại    : video");
                println!("title    : {}", mi.title);
                println!("uploader : {}", mi.uploader);
                println!("duration : {}", info::format_duration(mi.duration));
                println!("thumbnail: {}", mi.thumbnail);
                println!("formats  : {} mức chất lượng", mi.formats.len());
                for f in mi.formats.iter().take(10) {
                    println!("   {:>6}  ({})", f.label, f.id);
                }
            }
            Ok(info::Probe::Playlist(list)) => {
                println!("loại    : playlist/kênh");
                println!("title    : {}", list.title);
                println!("số video : {}", list.entries.len());
                for entry in list.entries.iter().take(10) {
                    println!("   {}", entry.url);
                }
            }
            Err(e) => {
                println!("LỖI: {e}");
                return Err(e);
            }
        }
    }

    if download {
        let Some(url) = url else {
            anyhow::bail!("--download cần một URL");
        };
        println!("\n-- tải thử: {url}");
        run_download(&ytdlp, url, template).await?;
    }

    println!("\nOK");
    Ok(())
}

/// Chạy thử luồng tải đầy đủ: tiến trình → file tạm → đổi tên → chuyển sang thư mục lưu.
async fn run_download(
    ytdlp: &std::path::Path,
    url: &str,
    template: Option<String>,
) -> Result<()> {
    let output_dir = paths::session_tmp_dir().join("selftest-output");
    let _ = tokio::fs::create_dir_all(&output_dir).await;

    let version = ytdlp::version(ytdlp, Lang::Vi).await.ok();
    let manager = Arc::new(JobManager::new_current(ToolConfig {
        ytdlp: ytdlp.to_path_buf(),
        ffmpeg: ffmpeg::find_existing().or_else(|| paths::find_in_path(ffmpeg::binary_name())),
        ytdlp_version: version,
        output_dir: output_dir.clone(),
    }));
    manager.set_options(Settings {
        filename_template: template,
        language: Lang::Vi,
        ..Default::default()
    });

    let job_id = manager.start(url.to_string(), "selftest".to_string(), FormatMode::Video, None);
    println!("job id        : {job_id}");

    // yt-dlp treo mạng (không byte nào chảy, ống stdout vẫn mở) khiến vòng
    // đọc tiến trình chờ vô hạn: CLI không có nút Huỷ như GUI nên phải tự
    // chốt hạn không tiến triển để lệnh kiểm tra kết thúc được.
    let mut last_sig: Option<(JobStatus, u64, u64)> = None;
    let mut last_change = std::time::Instant::now();
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let Some(job) = manager.find(&job_id) else {
            anyhow::bail!("job không còn tồn tại");
        };
        let sig = (job.status, job.downloaded, job.total);
        if last_sig != Some(sig) {
            last_sig = Some(sig);
            last_change = std::time::Instant::now();
        }
        println!(
            "  {:<12} {:>6}%  {:>10} bytes  {}",
            job.status.label(Lang::Vi),
            job.percent,
            job.downloaded,
            job.speed
        );
        match job.status {
            JobStatus::Done => {
                println!("file          : {:?}", job.path);
                println!("tên file      : {}", job.filename.clone().unwrap_or_default());
                let size = job
                    .path
                    .as_ref()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                println!("kích thước    : {size} bytes");
                if size == 0 {
                    anyhow::bail!("file kết quả rỗng");
                }
                break;
            }
            JobStatus::Error => {
                anyhow::bail!("tải thất bại: {}", job.error.unwrap_or_default())
            }
            JobStatus::Cancelled => anyhow::bail!("đã bị huỷ"),
            _ => {}
        }
        if last_change.elapsed() > std::time::Duration::from_secs(300) {
            anyhow::bail!("tải đứng quá lâu không tiến triển (300 giây), yt-dlp có thể đã treo");
        }
    }

    let _ = tokio::fs::remove_dir_all(&output_dir).await;
    Ok(())
}
