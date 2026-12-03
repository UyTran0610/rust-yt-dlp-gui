//! Chế độ tự kiểm tra (`--selftest`) — chạy không cần GUI để kiểm tra phần lõi.
//!
//! ```text
//! rust-yt-dlp-gui.exe --selftest            # kiểm tra yt-dlp + ffmpeg
//! rust-yt-dlp-gui.exe --selftest <url>      # kiểm tra thêm việc đọc metadata
//! ```

use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;

use crate::download::{FormatMode, JobManager, JobStatus, ToolConfig};
use crate::settings::CookieSource;
use crate::{ffmpeg, info, paths, ytdlp};

pub async fn run(url: Option<&str>, download: bool, install_ffmpeg: bool) -> Result<()> {
    paths::ensure_dirs()?;
    println!("== Rust yt-dlp GUI — self test ==");
    println!("thư mục dữ liệu : {}", paths::app_data_dir().display());

    // 1. yt-dlp: dùng bản app quản lý, nếu chưa có thì tải bản mới nhất.
    let ytdlp = ytdlp::managed_path();
    if !ytdlp.is_file() {
        println!("yt-dlp         : chưa có, đang tải bản mới nhất…");
        let version = ytdlp::install_latest(None).await?;
        println!("yt-dlp         : đã cài phiên bản {version}");
    } else {
        println!("yt-dlp         : {}", ytdlp.display());
    }
    println!("yt-dlp version : {}", ytdlp::version(&ytdlp).await?);

    // 2. ffmpeg.
    if install_ffmpeg {
        println!("ffmpeg         : đang tải bản dựng mới nhất…");
        ffmpeg::install_latest(None).await?;
        println!("ffmpeg         : đã cài vào {}", ffmpeg::managed_path().display());
    }
    match ffmpeg::find_in_path().or_else(|| {
        let managed = ffmpeg::managed_path();
        managed.is_file().then_some(managed)
    }) {
        Some(p) => println!("ffmpeg         : {}", p.display()),
        None => println!("ffmpeg         : chưa cài (cần cho ghép video / MP3)"),
    }

    // 3. Metadata (tuỳ chọn).
    if let Some(url) = url {
        println!("\n-- đọc metadata: {url}");
        match info::fetch(&ytdlp, url, CookieSource::None).await {
            Ok(mi) => {
                println!("title    : {}", mi.title);
                println!("uploader : {}", mi.uploader);
                println!("duration : {}", info::format_duration(mi.duration));
                println!("thumbnail: {}", mi.thumbnail);
                println!("formats  : {} mức chất lượng", mi.formats.len());
                for f in mi.formats.iter().take(10) {
                    println!("   {:>6}  ({})", f.label, f.id);
                }
            }
            Err(e) => {
                println!("LỖI: {e}");
                return Err(e);
            }
        }
    }

    // 4. Tải thử thật (tuỳ chọn).
    if download {
        let Some(url) = url else {
            anyhow::bail!("--download cần một URL");
        };
        println!("\n-- tải thử: {url}");
        run_download(&ytdlp, url).await?;
    }

    println!("\nOK");
    Ok(())
}

/// Chạy thử luồng tải đầy đủ: tiến trình → file tạm → đổi tên → chuyển sang thư mục lưu.
async fn run_download(ytdlp: &std::path::Path, url: &str) -> Result<()> {
    let output_dir = paths::tmp_dir().join("selftest-output");
    let _ = tokio::fs::create_dir_all(&output_dir).await;

    let rt = tokio::runtime::Handle::current();
    let _ = rt;
    let manager = Arc::new(JobManager::new_current(ToolConfig {
        ytdlp: ytdlp.to_path_buf(),
        ffmpeg: ffmpeg::find_in_path().or_else(|| {
            let managed = ffmpeg::managed_path();
            managed.is_file().then_some(managed)
        }),
        output_dir: output_dir.clone(),
    }));

    let job_id = manager.start(url.to_string(), "selftest".to_string(), FormatMode::Video, None);
    println!("job id        : {job_id}");

    loop {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let Some(job) = manager.find(&job_id) else {
            anyhow::bail!("job không còn tồn tại");
        };
        println!(
            "  {:<12} {:>6}%  {:>10} bytes  {}",
            job.status.label(),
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
            JobStatus::Cancelled => anyhow::bail!("đã bị hủy"),
            _ => {}
        }
    }

    let _ = tokio::fs::remove_dir_all(&output_dir).await;
    Ok(())
}

/// Đường dẫn thư mục lưu mặc định (dùng cho thông tin).
#[allow(dead_code)]
pub fn default_output_dir() -> PathBuf {
    paths::default_output_dir()
}
