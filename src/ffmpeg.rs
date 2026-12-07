//! Phát hiện và cài đặt ffmpeg (cần cho việc ghép video và chuyển sang MP3).

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

use crate::paths;

/// Bản dựng ffmpeg cho Windows — bản "essentials" (build tĩnh, ~114 MB).
#[cfg(target_os = "windows")]
const WINDOWS_BUILD_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

/// Trang trả về số phiên bản của bản dựng release mới nhất (văn bản thuần, ví dụ "7.1.1").
const RELEASE_VERSION_URL: &str = "https://www.gyan.dev/ffmpeg/builds/release-version";

/// Kích thước tải xuống (dùng để hiển thị cho người dùng).
pub const WINDOWS_BUILD_SIZE_MB: u64 = 114;

pub fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

/// Đường dẫn tới ffmpeg do app quản lý.
pub fn managed_path() -> PathBuf {
    paths::tools_dir().join(binary_name())
}

/// Tìm ffmpeg đã có sẵn: bản app quản lý trong thư mục `tools`, hoặc bản được
/// đặt cạnh file .exe (tiện khi chép sẵn theo app khi dùng bản portable).
pub fn find_existing() -> Option<PathBuf> {
    paths::find_tool_binary(binary_name())
}

/// Đọc phiên bản ffmpeg đang cài (ví dụ "7.1 (essentials)").
pub async fn version(path: &Path) -> Result<String> {
    let mut cmd = Command::new(path);
    cmd.arg("-version");
    cmd.kill_on_drop(true);
    crate::proc::hide_console_async(&mut cmd);
    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("{} không phản hồi trong 15 giây", path.display()))?
        .with_context(|| format!("Không chạy được {}", path.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or_default();
    // "ffmpeg version 7.1.1-essentials_build-www.gyan.dev Copyright ..."
    let raw = first.split_whitespace().nth(2).unwrap_or_default();
    let ver = short_version(raw);
    if ver.is_empty() {
        bail!("ffmpeg không trả về phiên bản");
    }
    Ok(ver)
}

/// Phiên bản ffmpeg mới nhất của bản dựng dùng để cài (ví dụ "7.1.1").
pub async fn latest_version() -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let text = client
        .get(RELEASE_VERSION_URL)
        .send()
        .await
        .context("Không kết nối được máy chủ ffmpeg")?
        .error_for_status()
        .context("Máy chủ ffmpeg trả về lỗi")?
        .text()
        .await
        .context("Dữ liệu phiên bản ffmpeg không hợp lệ")?;
    let ver = text.trim();
    if ver.is_empty() || ver.len() > 40 {
        bail!("Không đọc được phiên bản ffmpeg mới nhất");
    }
    Ok(ver.to_string())
}

/// Rút gọn chuỗi phiên bản ffmpeg cho dễ đọc.
///
/// "9.1-essentials_build-www.gyan.dev" → "9.1 (essentials)"
/// "n4.4.1" → "4.4.1"
pub fn short_version(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    // Bản cũ dùng tiền tố "n" (ví dụ "n4.4").
    let raw = raw.strip_prefix('n').unwrap_or(raw);

    let (number, rest) = match raw.split_once('-') {
        Some((n, r)) => (n, r),
        None => (raw, ""),
    };
    let number = number.trim();
    if number.is_empty() {
        return raw.to_string();
    }

    let flavor = if rest.contains("essentials") {
        "essentials"
    } else if rest.contains("full_build") || rest.contains("full") {
        "full"
    } else if rest.contains("lgpl") {
        "lgpl"
    } else {
        ""
    };

    if flavor.is_empty() {
        number.to_string()
    } else {
        format!("{number} ({flavor})")
    }
}

/// Lấy SHA-256 của bản dựng từ API text của gyan.dev (`<url>.sha256`).
async fn fetch_sha256(url: &str) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let text = client
        .get(url)
        .send()
        .await
        .context("Không kết nối được máy chủ ffmpeg")?
        .error_for_status()
        .context("Máy chủ ffmpeg không trả SHA-256")?
        .text()
        .await
        .context("Dữ liệu SHA-256 ffmpeg không hợp lệ")?;
    let hex = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("Máy chủ ffmpeg trả SHA-256 không hợp lệ");
    }
    Ok(hex)
}

/// Tải và giải nén ffmpeg cho Windows vào thư mục tools.
pub async fn install_latest(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<()> {
    paths::ensure_dirs()?;

    #[cfg(not(target_os = "windows"))]
    {
        let _ = progress;
        bail!(
            "Bản cài tự động ffmpeg hiện chỉ hỗ trợ Windows. \
             Hãy cài ffmpeg thủ công (https://ffmpeg.org/download.html) rồi trỏ đường dẫn trong Cài đặt."
        );
    }

    #[cfg(target_os = "windows")]
    {
        let zip_path = paths::tools_dir().join("ffmpeg-build.zip");
        // Lấy hash TRƯỚC khi tải: hash phải là của đúng bản mirror đang phục vụ,
        // lấy sau khi tải thì mirror đổi bản là không phát hiện được.
        let expected_sha = fetch_sha256(&format!("{WINDOWS_BUILD_URL}.sha256")).await;
        crate::ytdlp::download_file(
            WINDOWS_BUILD_URL,
            &zip_path,
            300 * 1024 * 1024,
            std::time::Duration::from_secs(900),
            progress,
        )
        .await
        .context("Tải bản dựng ffmpeg thất bại")?;

        let verified = match &expected_sha {
            Ok(hex) => crate::ytdlp::verify_sha256(&zip_path, hex).await,
            Err(e) => Err(anyhow::anyhow!("{e:#}")),
        };
        if let Err(e) = verified {
            let _ = std::fs::remove_file(&zip_path);
            return Err(e).context("File ffmpeg vừa tải không khớp SHA-256");
        }

        let file = std::fs::File::open(&zip_path)
            .with_context(|| format!("Không mở được {}", zip_path.display()))?;
        let mut archive = zip::ZipArchive::new(file).context("File tải về không phải zip hợp lệ")?;

        let target = managed_path();
        let tmp_target =
            paths::tools_dir().join(format!("{}.new", binary_name()));
        let mut extracted = false;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().unwrap_or_default().to_string();
            if name.ends_with(binary_name()) {
                let mut out = std::fs::File::create(&tmp_target)
                    .with_context(|| format!("Không tạo được {}", tmp_target.display()))?;
                std::io::copy(&mut entry, &mut out)?;
                extracted = true;
                break;
            }
        }

        let _ = std::fs::remove_file(&zip_path);
        if !extracted {
            bail!("Không tìm thấy ffmpeg trong file tải về");
        }
        // Chạy thử từ file tạm trước khi thay bản đang dùng.
        if let Err(e) = version(&tmp_target).await {
            let _ = std::fs::remove_file(&tmp_target);
            return Err(e).context("File ffmpeg vừa tải không chạy được");
        }
        crate::ytdlp::replace_file(&tmp_target, &target)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_version_simplifies_build_name() {
        assert_eq!(short_version("9.1-essentials_build-www.gyan.dev"), "9.1 (essentials)");
        assert_eq!(short_version("7.1.1-essentials_build-www.gyan.dev"), "7.1.1 (essentials)");
        assert_eq!(short_version("6.0-full_build"), "6.0 (full)");
        assert_eq!(short_version("4.4.1"), "4.4.1");
        assert_eq!(short_version("n4.4"), "4.4");
        assert_eq!(short_version(""), "");
    }
}