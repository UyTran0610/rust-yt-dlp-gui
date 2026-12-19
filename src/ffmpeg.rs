//! Phát hiện và cài đặt ffmpeg (cần cho việc ghép video và chuyển sang MP3).

use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};

use crate::i18n::Lang;
use crate::paths;

/// Bản dựng ffmpeg cho Windows — bản "essentials" (build tĩnh, ~114 MB).
#[cfg(target_os = "windows")]
const WINDOWS_BUILD_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

/// Trang trả về số phiên bản của bản dựng release mới nhất (văn bản thuần, ví dụ "7.1.1").
const RELEASE_VERSION_URL: &str = "https://www.gyan.dev/ffmpeg/builds/release-version";

/// Nguồn dự phòng trên GitHub khi gyan.dev không phục vụ (ví dụ trả 503 toàn máy chủ).
#[cfg(target_os = "windows")]
const GITHUB_RELEASE_API: &str =
    "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/tags/latest";

/// Kích thước tải xuống (dùng để hiển thị cho người dùng).
pub const WINDOWS_BUILD_SIZE_MB: u64 = 114;

pub fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

pub fn managed_path() -> PathBuf {
    paths::tools_dir().join(binary_name())
}

/// Tìm ffmpeg đã có sẵn: bản app quản lý trong thư mục `tools`, hoặc bản được
/// đặt cạnh file .exe (tiện khi chép sẵn theo app khi dùng bản portable).
pub fn find_existing() -> Option<PathBuf> {
    paths::find_tool_binary(binary_name())
}

/// Đọc phiên bản ffmpeg đang cài (ví dụ "7.1 (essentials)").
pub async fn version(path: &Path, lang: Lang) -> Result<String> {
    let first = crate::ytdlp::first_line_version(path, "-version", lang).await?;
    // "ffmpeg version 7.1.1-essentials_build-www.gyan.dev Copyright ..."
    let raw = first.split_whitespace().nth(2).unwrap_or_default();
    let ver = short_version(raw);
    if ver.is_empty() {
        bail!("{}", lang.strings().ffmpeg_no_version);
    }
    Ok(ver)
}

/// Phiên bản ffmpeg mới nhất của bản dựng dùng để cài (ví dụ "7.1.1").
pub async fn latest_version(lang: Lang) -> Result<String> {
    let resp = crate::ytdlp::api_client()
        .get(RELEASE_VERSION_URL)
        .send()
        .await
        .context(lang.strings().ffmpeg_server_unreachable)?;
    // Nêu mã trạng thái: gyan.dev hay trả 503 khi quá tải, nói chung chung
    // khiến người dùng tưởng máy chủ thiếu dữ liệu.
    let status = resp.status();
    if !status.is_success() {
        bail!("{}", lang.ffmpeg_server_status_latest(status));
    }
    let text = resp
        .text()
        .await
        .context(lang.strings().ffmpeg_version_data_invalid)?;
    let ver = text.trim();
    if ver.is_empty() || ver.len() > 40 {
        bail!("{}", lang.strings().ffmpeg_latest_unreadable);
    }
    Ok(ver.to_string())
}

/// Rút gọn chuỗi phiên bản ffmpeg cho dễ đọc.
///
/// "9.1-essentials_build-www.gyan.dev" → "9.1 (essentials)"
/// "n4.4.1" → "4.4.1"
/// "N-129635-g3d9c1e0" (bản dựng BtbN) → "129635"
pub fn short_version(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    // Tiền tố "n"/"N" (bản cũ "n4.4", BtbN "N-129635-…"): chỉ bỏ khi ngay
    // sau là số hoặc dấu "-", không đụng chữ thường bắt đầu bằng n.
    let raw = match raw.strip_prefix(['n', 'N']) {
        Some(rest)
            if rest.starts_with(|c: char| c.is_ascii_digit())
                || rest.starts_with('-') =>
        {
            rest
        }
        _ => raw,
    };

    let (number, rest) = match raw.split_once('-') {
        Some((n, r)) => (n, r),
        None => (raw, ""),
    };
    let number = number.trim();
    if number.is_empty() {
        // "N-129635-…" sau khi bỏ N: phần số nằm đầu `rest`.
        let first = rest.split('-').next().unwrap_or_default().trim();
        if first.starts_with(|c: char| c.is_ascii_digit()) {
            return first.to_string();
        }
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
async fn fetch_sha256(url: &str, lang: Lang) -> Result<String> {
    let resp = crate::ytdlp::api_client()
        .get(url)
        .send()
        .await
        .context(lang.strings().ffmpeg_server_unreachable)?;
    let status = resp.status();
    if !status.is_success() {
        bail!("{}", lang.ffmpeg_server_status_sha(status));
    }
    let text = resp
        .text()
        .await
        .context(lang.strings().ffmpeg_sha_data_invalid)?;
    let hex = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("{}", lang.strings().ffmpeg_sha_invalid);
    }
    Ok(hex)
}

pub async fn install_latest(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<()> {
    paths::ensure_dirs()?;

    #[cfg(not(target_os = "windows"))]
    {
        let _ = progress;
        bail!("{}", lang.strings().ffmpeg_windows_only_hint);
    }

    #[cfg(target_os = "windows")]
    {
        match install_from_gyan(progress, lang).await {
            Ok(()) => Ok(()),
            Err(primary) => install_from_github(progress, lang).await.map_err(|fallback| {
                anyhow!(
                    "{}",
                    lang.ffmpeg_install_both_failed(format!("{primary:#}"), format!("{fallback:#}"))
                )
            }),
        }
    }
}

/// Chọn asset LGPL tĩnh của nhánh phát hành mới nhất trong release dự phòng.
fn pick_fallback_asset(assets: &[serde_json::Value]) -> Option<&serde_json::Value> {
    let mut best: Option<(&serde_json::Value, Vec<u64>)> = None;
    for asset in assets {
        let Some(name) = asset.get("name").and_then(|n| n.as_str()) else {
            continue;
        };
        let Some(rest) = name.strip_prefix("ffmpeg-n") else {
            continue;
        };
        let Some((ver, tail)) = rest.split_once("-latest-win64-lgpl-") else {
            continue;
        };
        // Hậu tố phải khớp phiên bản nhánh (bản "-shared" đã bị mẫu tách trên loại).
        if tail != format!("{ver}.zip") {
            continue;
        }
        let ver = crate::download::version_numbers(ver);
        if best.as_ref().is_none_or(|(_, best_ver)| ver > *best_ver) {
            best = Some((asset, ver));
        }
    }
    best.map(|(asset, _)| asset)
}

/// Asset ffmpeg dự phòng từ GitHub API: (url tải, dung lượng, digest SHA-256).
/// Thiếu digest thì không cài, như yt-dlp/Deno.
#[cfg(target_os = "windows")]
async fn github_asset(lang: Lang) -> Result<(String, u64, String)> {
    let json = crate::ytdlp::github_release_json(GITHUB_RELEASE_API, lang).await?;
    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let asset = pick_fallback_asset(&assets)
        .ok_or_else(|| anyhow!("{}", lang.strings().ffmpeg_lgpl_not_found))?;
    let info = crate::ytdlp::asset_with_digest(asset, lang)?;
    Ok((info.url, info.size, info.digest))
}

#[cfg(target_os = "windows")]
async fn install_from_gyan(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<()> {
    // Lấy hash TRƯỚC khi tải: hash phải là của đúng bản mirror đang phục vụ,
    // lấy sau khi tải thì mirror đổi bản là không phát hiện được. Lỗi lấy
    // hash phải dừng ngay, không tải 114 MB rồi mới vứt đi.
    let digest = fetch_sha256(&format!("{WINDOWS_BUILD_URL}.sha256"), lang).await?;
    download_and_install(WINDOWS_BUILD_URL, &digest, 300 * 1024 * 1024, progress, lang).await
}

#[cfg(target_os = "windows")]
async fn install_from_github(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<()> {
    let (url, size, digest) = github_asset(lang).await?;
    // Trần cao hơn dung lượng GitHub báo một chút, như đường yt-dlp.
    let max_bytes = if size > 0 {
        size + size / 10
    } else {
        300 * 1024 * 1024
    };
    download_and_install(&url, &digest, max_bytes, progress, lang).await
}

/// Tải zip theo digest đã lấy trước, kiểm SHA-256, chạy thử rồi mới thay bản đang dùng.
#[cfg(target_os = "windows")]
async fn download_and_install(
    url: &str,
    digest: &str,
    max_bytes: u64,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<()> {
    let target = managed_path();
    let tmp_target = crate::ytdlp::download_verify_extract(
        url,
        digest,
        "ffmpeg-build.zip",
        binary_name(),
        max_bytes,
        // Không hạn tổng: chỉ còn hạn đứng sóng 60s/chunk (xem download_file).
        std::time::Duration::ZERO,
        progress,
        lang,
    )
    .await
    .with_context(|| lang.ffmpeg_build_download_failed(url))?;
    // Chạy thử từ file tạm trước khi thay bản đang dùng.
    if let Err(e) = version(&tmp_target, lang).await {
        let _ = std::fs::remove_file(&tmp_target);
        return Err(e).context(lang.strings().ffmpeg_downloaded_unrunnable);
    }
    crate::ytdlp::replace_file(&tmp_target, &target, lang)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_fallback_asset_chooses_newest_versioned_lgpl_zip() {
        let asset = |name: &str| serde_json::json!({ "name": name });
        let assets = vec![
            asset("ffmpeg-master-latest-win64-lgpl.zip"),
            asset("ffmpeg-n8.1-latest-win64-lgpl-8.1.zip"),
            asset("ffmpeg-n9.1-latest-win64-lgpl-9.1.zip"),
            asset("ffmpeg-n9.1-latest-win64-gpl-9.1.zip"),
            asset("ffmpeg-n9.1-latest-win64-lgpl-shared-9.1.zip"),
            asset("checksums.sha256"),
        ];
        let picked = pick_fallback_asset(&assets).unwrap();
        assert_eq!(
            picked.get("name").and_then(|n| n.as_str()),
            Some("ffmpeg-n9.1-latest-win64-lgpl-9.1.zip")
        );
        assert!(pick_fallback_asset(&[asset("ffmpeg-master-latest-win64-lgpl.zip")]).is_none());
    }

    #[test]
    fn short_version_simplifies_build_name() {
        assert_eq!(short_version("9.1-essentials_build-www.gyan.dev"), "9.1 (essentials)");
        assert_eq!(short_version("7.1.1-essentials_build-www.gyan.dev"), "7.1.1 (essentials)");
        assert_eq!(short_version("6.0-full_build"), "6.0 (full)");
        assert_eq!(short_version("4.4.1"), "4.4.1");
        assert_eq!(short_version("n4.4"), "4.4");
        assert_eq!(short_version(""), "");
    }

    #[test]
    fn short_version_handles_uppercase_n_btb_builds() {
        // Bản BtbN in "ffmpeg version N-129635-g…": trước đây rút còn "N"
        // → không có số nào → app báo có bản mới vĩnh viễn.
        assert_eq!(short_version("N-129635-g3d9c1e0a2"), "129635");
        assert_eq!(short_version("N129635"), "129635");
        assert_eq!(short_version("N8.1"), "8.1");
        assert_eq!(short_version("n-129635-gabc"), "129635");
        assert!(
            crate::tools::is_newer_version("9.1", &short_version("N-129635-g3d9c1e0a2")),
            "bản dựng N-129635 phải được coi là cũ để còn nhắc cập nhật"
        );
    }
}