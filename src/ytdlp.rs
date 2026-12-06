//! Quản lý binary yt-dlp: tìm trong hệ thống, tải bản mới nhất từ GitHub, cập nhật.

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::paths;
use crate::settings::UpdateChannel;

const API_LATEST: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const API_NIGHTLY: &str = "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest";
const REPO_LABEL: &str = "yt-dlp/yt-dlp";
const REPO_LABEL_NIGHTLY: &str = "yt-dlp/yt-dlp-nightly-builds";

/// Tên file binary theo hệ điều hành.
pub fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else {
        "yt-dlp"
    }
}

/// Đường dẫn tới bản yt-dlp do app quản lý.
pub fn managed_path() -> PathBuf {
    paths::tools_dir().join(binary_name())
}

/// Tìm yt-dlp đã có sẵn: bản app quản lý trong thư mục `tools`, hoặc bản được
/// đặt cạnh file .exe (tiện khi chép sẵn theo app khi dùng bản portable).
pub fn find_existing() -> Option<PathBuf> {
    let managed = managed_path();
    if managed.is_file() {
        return Some(managed);
    }
    let sidecar = paths::app_data_dir().join(binary_name());
    sidecar.is_file().then_some(sidecar)
}

/// Tìm yt-dlp trong biến môi trường PATH.
pub fn find_in_path() -> Option<PathBuf> {
    let exe = if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(exe))
        .find(|p| p.is_file())
}

/// Đọc phiên bản của một binary yt-dlp.
pub async fn version(path: &Path) -> Result<String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version");
    cmd.kill_on_drop(true);
    crate::proc::hide_console_async(&mut cmd);
    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| anyhow!("{} không phản hồi trong 15 giây", path.display()))?
        .with_context(|| format!("Không chạy được {}", path.display()))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        bail!("yt-dlp không trả về phiên bản");
    }
    Ok(text)
}

/// Thông tin release mới nhất trên GitHub.
#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
}

/// Lấy release mới nhất từ GitHub API theo kênh cập nhật.
pub async fn latest_release(channel: UpdateChannel) -> Result<Release> {
    let api = match channel {
        UpdateChannel::Stable => API_LATEST,
        UpdateChannel::Nightly => API_NIGHTLY,
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let resp = client
        .get(api)
        .send()
        .await
        .context("Không kết nối được GitHub")?
        .error_for_status()
        .context("GitHub trả về lỗi khi tải thông tin release")?;
    let json: serde_json::Value = resp.json().await.context("Dữ liệu release không hợp lệ")?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let wanted = binary_name();
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(wanted))
        .ok_or_else(|| anyhow!("Không tìm thấy binary yt-dlp trong release {tag}"))?;

    let download_url = asset
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Release {tag} thiếu đường dẫn tải về"))?
        .to_string();
    let asset_name = asset
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(wanted)
        .to_string();

    Ok(Release {
        tag,
        asset_name,
        download_url,
    })
}

/// Phiên bản mới nhất trên GitHub (tag release, ví dụ "2026.11.20").
pub async fn latest_version(channel: UpdateChannel) -> Result<String> {
    let release = latest_release(channel).await?;
    if release.tag.trim().is_empty() {
        bail!("GitHub không trả về số phiên bản");
    }
    Ok(release.tag.trim().to_string())
}

/// Tải một URL về file, báo cáo tiến trình (bytes đã tải / tổng).
pub async fn download_file(
    url: &str,
    dest: &Path,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<u64> {
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let resp = client
        .get(url)
        .send()
        .await
        .context("Không tải được file")?
        .error_for_status()
        .with_context(|| format!("Tải thất bại: {url}"))?;

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(dest)
        .await
        .with_context(|| format!("Không tạo được file {}", dest.display()))?;
    let mut stream = resp.bytes_stream();
    let mut written: u64 = 0;

    while let Some(chunk) = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        stream.next(),
    )
    .await
    .map_err(|_| anyhow!("Quá 60 giây không nhận được dữ liệu khi tải file"))?
    {
        let chunk = chunk.context("Lỗi khi tải dữ liệu")?;
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
        if let Some(tx) = progress {
            let _ = tx.send((written, total));
        }
    }
    file.flush().await?;
    Ok(written)
}

/// Ghi đè file đích một cách an toàn (trên Windows file đang chạy sẽ không bị ghi đè).
pub(crate) fn replace_file(new_path: &Path, target: &Path) -> Result<()> {
    if !target.exists() {
        std::fs::rename(new_path, target)
            .with_context(|| format!("Không cài được {}", target.display()))?;
        return Ok(());
    }

    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "yt-dlp".into());
    let backup = target.with_file_name(format!("{file_name}.old"));
    let _ = std::fs::remove_file(&backup);

    let backed_up = std::fs::rename(target, &backup).is_ok();
    if !backed_up {
        // File đang bị dùng (đang chạy) — thử xoá trực tiếp.
        std::fs::remove_file(target).with_context(|| {
            format!(
                "Không ghi đè được {} — hãy đóng app hoặc tắt tiến trình yt-dlp đang chạy",
                target.display()
            )
        })?;
    }

    if std::fs::rename(new_path, target).is_err() {
        if backed_up {
            let _ = std::fs::rename(&backup, target);
        }
        bail!("Không cài được bản yt-dlp mới");
    }
    if backed_up {
        let _ = std::fs::remove_file(&backup);
    }
    Ok(())
}

/// Tải và cài đặt bản yt-dlp mới nhất vào thư mục tools của app.
///
/// Trả về phiên bản sau khi cập nhật.
pub async fn install_latest(
    channel: UpdateChannel,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<String> {
    paths::ensure_dirs()?;
    let release = latest_release(channel).await?;
    let target = managed_path();
    let tmp = paths::tools_dir().join(format!("{}.new", binary_name()));

    download_file(&release.download_url, &tmp, progress)
        .await
        .with_context(|| format!("Tải {} thất bại", release.asset_name))?;

    // Chạy thử từ file tạm trước khi thay bản đang dùng.
    let ver = match version(&tmp).await {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e).context("File yt-dlp vừa tải không chạy được");
        }
    };

    replace_file(&tmp, &target)?;
    Ok(ver)
}

/// Nhãn hiển thị cho nguồn binary đang dùng.
pub fn source_label(path: &Path) -> &'static str {
    if path == managed_path() {
        "app-managed"
    } else {
        "custom"
    }
}

pub fn repo_label(channel: UpdateChannel) -> &'static str {
    match channel {
        UpdateChannel::Stable => REPO_LABEL,
        UpdateChannel::Nightly => REPO_LABEL_NIGHTLY,
    }
}