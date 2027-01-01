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
use crate::settings::{JsRuntimeChoice, Settings, UpdateChannel};
use crate::{ffmpeg, info, jsruntime, paths, ytdlp};

pub async fn run(
    url: Option<&str>,
    download: bool,
    install_ffmpeg: bool,
    allow_custom_tools: bool,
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

    // Đọc settings như GUI: CLI mà bỏ qua proxy/cookie/đường dẫn riêng sẽ báo
    // lỗi mạng oan trên máy chỉ ra được mạng qua proxy.
    let settings = match Settings::load_with_notice() {
        Ok((s, Some(notice))) => {
            println!("cảnh báo settings: {notice}");
            s
        }
        Ok((s, None)) => s,
        Err(_) => Settings::default(),
    };

    let ytdlp = resolve_tool_path(&settings.ytdlp_path, ytdlp::find_existing, ytdlp::binary_name())
        .unwrap_or_else(ytdlp::managed_path);
    // Đường dẫn riêng trong settings chưa từng được chạy thử: GUI không tự
    // chạy nó lúc khởi động, CLI cũng vậy trừ khi người dùng truyền cờ riêng.
    // File riêng không còn tồn tại vẫn rơi về bản quản lý như trước.
    let ytdlp_custom = Settings::tool_path(&settings.ytdlp_path).map(std::path::PathBuf::from);
    if custom_tool_blocked(&settings.ytdlp_path, allow_custom_tools)
        && ytdlp_custom.is_some()
        && ytdlp_custom.as_deref() == Some(ytdlp.as_path())
    {
        println!(
            "yt-dlp         : đường dẫn riêng chưa chạy thử: {} (thêm --allow-custom-tools để chạy)",
            ytdlp.display()
        );
        anyhow::bail!("đường dẫn yt-dlp riêng chưa được kiểm tra; thêm --allow-custom-tools để chạy");
    }
    if !ytdlp.is_file() {
        println!("yt-dlp         : chưa có, đang tải bản mới nhất…");
        let _install_lock = paths::SessionLock::try_lock(
            &paths::tools_dir().join(".install-yt-dlp.lock"),
        )
        .map_err(|_| anyhow::anyhow!("yt-dlp đang được cài bởi tiến trình khác"))?;
        let version = ytdlp::install_latest(UpdateChannel::Stable, None, Lang::Vi).await?;
        println!("yt-dlp         : đã cài phiên bản {version}");
    } else {
        println!("yt-dlp         : {}", ytdlp.display());
    }
    println!("yt-dlp version : {}", ytdlp::version(&ytdlp, Lang::Vi).await?);

    if install_ffmpeg && Settings::tool_path(&settings.ffmpeg_path).is_none() {
        println!("ffmpeg         : đang tải bản dựng mới nhất…");
        let _install_lock = paths::SessionLock::try_lock(
            &paths::tools_dir().join(".install-ffmpeg.lock"),
        )
        .map_err(|_| anyhow::anyhow!("ffmpeg đang được cài bởi tiến trình khác"))?;
        ffmpeg::install_latest(None, Lang::Vi).await?;
        println!("ffmpeg         : đã cài vào {}", ffmpeg::managed_path().display());
    }
    let mut ffmpeg_path = resolve_tool_path(
        &settings.ffmpeg_path,
        ffmpeg::find_existing,
        ffmpeg::binary_name(),
    );
    let ffmpeg_custom = Settings::tool_path(&settings.ffmpeg_path).map(std::path::PathBuf::from);
    match &ffmpeg_custom {
        Some(custom)
            if custom_tool_blocked(&settings.ffmpeg_path, allow_custom_tools)
                && ffmpeg_path.as_deref() == Some(custom.as_path()) =>
        {
            println!(
                "ffmpeg         : đường dẫn riêng chưa chạy thử: {} (thêm --allow-custom-tools để chạy)",
                custom.display()
            );
            ffmpeg_path = None;
        }
        _ => {}
    }
    match &ffmpeg_path {
        Some(p) => println!("ffmpeg         : {}", p.display()),
        None => println!("ffmpeg         : chưa cài (cần cho ghép video / MP3)"),
    }

    // 3. JavaScript runtime (Deno/Node) — cần cho YouTube từ yt-dlp 2025.11.12.
    if settings.js_runtime == JsRuntimeChoice::None {
        println!("js runtime     : tắt trong cài đặt");
    } else {
        match jsruntime::resolve(settings.js_runtime) {
            Some(rt) => println!(
                "js runtime     : {} ({})",
                rt.kind.label(),
                rt.path.display()
            ),
            None => println!(
                "js runtime     : chưa có (YouTube có thể thiếu định dạng chất lượng cao)"
            ),
        }
    }

    if let Some(url) = url {
        println!("\n-- đọc metadata: {url}");
        let opts = info::FetchOptions {
            cookie_source: settings.cookie_source,
            cookies_file: Settings::trimmed(&settings.cookies_file),
            vcodec_prefix: settings.video_codec.vcodec_prefix().map(str::to_string),
            proxy: Settings::trimmed(&settings.proxy),
            js_runtime_choice: settings.js_runtime,
            extra_args: settings.extra_args(),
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
        run_download(&ytdlp, ffmpeg_path, url, settings, template).await?;
    }

    println!("\nOK");
    Ok(())
}

/// Đường dẫn công cụ như GUI: riêng trong settings (chỉ khi có file thật) →
/// bản app quản lý/cạnh exe → `PATH`.
fn resolve_tool_path(
    custom: &Option<String>,
    managed: fn() -> Option<std::path::PathBuf>,
    name: &str,
) -> Option<std::path::PathBuf> {
    Settings::tool_path(custom)
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(managed)
        .or_else(|| paths::find_in_path(name))
}

fn custom_tool_blocked(custom: &Option<String>, allow_custom: bool) -> bool {
    !allow_custom && Settings::tool_path(custom).is_some()
}

/// Cập nhật mốc tiến triển của lượt tải thử: tín hiệu đổi thì đặt lại mốc,
/// giữ nguyên thì giữ mốc — hạn 300 giây ở `run_download` tính từ mốc này
/// nên hàm thuần này quyết định CLI treo hay thoát khi yt-dlp đứng mạng.
fn note_progress(
    last_sig: &mut Option<(JobStatus, u64, u64)>,
    last_change: &mut std::time::Instant,
    sig: (JobStatus, u64, u64),
) {
    if *last_sig != Some(sig) {
        *last_sig = Some(sig);
        *last_change = std::time::Instant::now();
    }
}

/// Chạy thử luồng tải đầy đủ: tiến trình → file tạm → đổi tên → chuyển sang thư mục lưu.
async fn run_download(
    ytdlp: &std::path::Path,
    ffmpeg_path: Option<std::path::PathBuf>,
    url: &str,
    settings: Settings,
    template: Option<String>,
) -> Result<()> {
    let output_dir = paths::session_tmp_dir().join("selftest-output");
    let _ = tokio::fs::create_dir_all(&output_dir).await;

    let version = ytdlp::version(ytdlp, Lang::Vi).await.ok();
    let manager = Arc::new(JobManager::new_current(ToolConfig {
        ytdlp: ytdlp.to_path_buf(),
        ffmpeg: ffmpeg_path,
        ytdlp_version: version,
        output_dir: output_dir.clone(),
    }));
    manager.set_options(Settings {
        filename_template: template.or_else(|| settings.filename_template.clone()),
        language: Lang::Vi,
        ..settings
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
        note_progress(&mut last_sig, &mut last_change, sig);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    static MANAGED_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    fn managed_path() -> Option<PathBuf> {
        MANAGED_PATH.get().cloned()
    }

    #[test]
    fn resolve_tool_path_prefers_existing_custom_then_managed() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-selftest-resolve-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let custom = dir.join("custom.exe");
        let managed = dir.join("managed.exe");
        std::fs::write(&custom, b"x").unwrap();
        std::fs::write(&managed, b"x").unwrap();
        let missing = dir.join("missing.exe");
        let _ = MANAGED_PATH.set(managed.clone());

        assert_eq!(
            resolve_tool_path(&Some(custom.to_string_lossy().to_string()), managed_path, "managed.exe"),
            Some(custom.clone())
        );
        assert_eq!(
            resolve_tool_path(&Some(missing.to_string_lossy().to_string()), managed_path, "managed.exe"),
            Some(managed.clone())
        );
        assert_eq!(
            resolve_tool_path(&None, managed_path, "managed.exe"),
            Some(managed)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_tool_blocked_until_explicitly_allowed() {
        let custom = Some("C:\\somewhere\\yt-dlp.exe".to_string());
        assert!(custom_tool_blocked(&custom, false));
        assert!(!custom_tool_blocked(&custom, true));
        assert!(!custom_tool_blocked(&None, false));
        assert!(!custom_tool_blocked(&Some("  ".to_string()), false));
    }

    #[test]
    fn note_progress_only_resets_stall_clock_on_change() {
        let mut last_sig: Option<(JobStatus, u64, u64)> = None;
        let mut last_change =
            std::time::Instant::now() - std::time::Duration::from_secs(10);
        let sig = (JobStatus::Downloading, 5, 10);

        note_progress(&mut last_sig, &mut last_change, sig);
        assert_eq!(last_sig, Some(sig));
        assert!(last_change.elapsed() < std::time::Duration::from_secs(1));

        // Tín hiệu giữ nguyên: mốc không được đặt lại, nếu không hạn 300 giây
        // sẽ lùi mãi và CLI treo vô hạn trước yt-dlp đứng mạng.
        let marked = last_change;
        note_progress(&mut last_sig, &mut last_change, sig);
        assert_eq!(last_change, marked);

        note_progress(
            &mut last_sig,
            &mut last_change,
            (JobStatus::Downloading, 6, 10),
        );
        assert_eq!(last_sig, Some((JobStatus::Downloading, 6, 10)));
        assert!(last_change.elapsed() < std::time::Duration::from_secs(1));
    }
}
