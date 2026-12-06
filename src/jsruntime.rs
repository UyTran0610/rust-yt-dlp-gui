//! Phát hiện và cài đặt JavaScript runtime (Deno/Node/QuickJS/Bun) cho yt-dlp.
//!
//! Từ yt-dlp 2025.11.12, YouTube cần một JS runtime bên ngoài để giải mã chữ ký
//! video (`n`/`sig`). Không có runtime thì một số video sẽ thiếu định dạng chất
//! lượng cao hoặc báo lỗi trích xuất.
//!
//! yt-dlp chỉ bật `deno` mặc định; các runtime khác phải bật tay bằng
//! `--js-runtimes <tên>[:<đường dẫn>]`.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

use crate::paths;
use crate::settings::JsRuntimeChoice;

/// API release mới nhất của Deno.
const DENO_RELEASE_API: &str = "https://api.github.com/repos/denoland/deno/releases/latest";

/// Loại JS runtime mà yt-dlp hỗ trợ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsRuntimeKind {
    Deno,
    Node,
    QuickJs,
    Bun,
}

impl JsRuntimeKind {
    /// Tên mà yt-dlp dùng trong `--js-runtimes`.
    pub fn yt_dlp_name(self) -> &'static str {
        match self {
            JsRuntimeKind::Deno => "deno",
            JsRuntimeKind::Node => "node",
            JsRuntimeKind::QuickJs => "quickjs",
            JsRuntimeKind::Bun => "bun",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            JsRuntimeKind::Deno => "Deno",
            JsRuntimeKind::Node => "Node.js",
            JsRuntimeKind::QuickJs => "QuickJS",
            JsRuntimeKind::Bun => "Bun",
        }
    }

    /// Tên file thực thi (không đuôi) của từng runtime.
    fn base_names(self) -> &'static [&'static str] {
        match self {
            JsRuntimeKind::Deno => &["deno"],
            JsRuntimeKind::Node => &["node"],
            JsRuntimeKind::QuickJs => &["quickjs", "qjs"],
            JsRuntimeKind::Bun => &["bun"],
        }
    }
}

/// Thứ tự ưu tiên của yt-dlp: deno → node → quickjs → bun.
const PRIORITY: [JsRuntimeKind; 4] = [
    JsRuntimeKind::Deno,
    JsRuntimeKind::Node,
    JsRuntimeKind::QuickJs,
    JsRuntimeKind::Bun,
];

/// Một JS runtime đã tìm thấy trên máy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsRuntime {
    pub kind: JsRuntimeKind,
    pub path: PathBuf,
}

impl JsRuntime {
    /// Giá trị truyền cho `--js-runtimes` (kèm đường dẫn để không phụ thuộc PATH).
    pub fn js_runtimes_arg(&self) -> String {
        format!("{}:{}", self.kind.yt_dlp_name(), self.path.display())
    }
}

/// Tên file thực thi đầy đủ (có đuôi .exe trên Windows).
fn exe_names(kind: JsRuntimeKind) -> Vec<String> {
    if cfg!(target_os = "windows") {
        kind
            .base_names()
            .iter()
            .map(|b| format!("{b}.exe"))
            .collect()
    } else {
        kind.base_names().iter().map(|b| b.to_string()).collect()
    }
}

/// Đường dẫn tới bản Deno do app quản lý (đặt cạnh yt-dlp.exe).
pub fn managed_deno_path() -> PathBuf {
    paths::tools_dir().join(exe_names(JsRuntimeKind::Deno)[0].clone())
}

/// Tìm một loại runtime cụ thể trên máy.
///
/// Thứ tự dò: thư mục `tools` (bản app quản lý) → cạnh file .exe → PATH.
pub fn find_kind(kind: JsRuntimeKind) -> Option<PathBuf> {
    for name in exe_names(kind) {
        let managed = paths::tools_dir().join(&name);
        if managed.is_file() {
            return Some(managed);
        }
        let sidecar = paths::app_data_dir().join(&name);
        if sidecar.is_file() {
            return Some(sidecar);
        }
    }
    for name in exe_names(kind) {
        if let Some(p) = paths::find_in_path(&name) {
            return Some(p);
        }
    }
    None
}

/// Tìm JS runtime theo lựa chọn của người dùng.
///
/// `Auto` dò theo thứ tự ưu tiên của yt-dlp; `None` không dùng runtime nào.
pub fn resolve(choice: JsRuntimeChoice) -> Option<JsRuntime> {
    let kinds: &[JsRuntimeKind] = match choice {
        JsRuntimeChoice::None => &[],
        JsRuntimeChoice::Deno => &[JsRuntimeKind::Deno],
        JsRuntimeChoice::Node => &[JsRuntimeKind::Node],
        JsRuntimeChoice::Auto => &PRIORITY,
    };
    for kind in kinds {
        if let Some(path) = find_kind(*kind) {
            return Some(JsRuntime {
                kind: *kind,
                path,
            });
        }
    }
    None
}

/// Đọc phiên bản của một JS runtime (ví dụ "deno 2.9.8").
pub async fn version(path: &Path) -> Result<String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version");
    cmd.kill_on_drop(true);
    crate::proc::hide_console_async(&mut cmd);
    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("{} không phản hồi trong 15 giây", path.display()))?
        .with_context(|| format!("Không chạy được {}", path.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or_default().trim().to_string();
    if first.is_empty() {
        bail!("JS runtime không trả về phiên bản");
    }
    Ok(first)
}

/// Tên file zip của Deno theo hệ điều hành.
fn deno_asset_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        if cfg!(target_arch = "aarch64") {
            return "deno-aarch64-pc-windows-msvc.zip";
        }
        return "deno-x86_64-pc-windows-msvc.zip";
    }
    #[cfg(target_os = "macos")]
    {
        if cfg!(target_arch = "aarch64") {
            return "deno-aarch64-apple-darwin.zip";
        }
        return "deno-x86_64-apple-darwin.zip";
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if cfg!(target_arch = "aarch64") {
            return "deno-aarch64-unknown-linux-gnu.zip";
        }
        return "deno-x86_64-unknown-linux-gnu.zip";
    }
    #[allow(unreachable_code)]
    "deno-x86_64-unknown-linux-gnu.zip"
}

/// Phiên bản Deno mới nhất trên GitHub.
pub async fn latest_version() -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let resp = client
        .get(DENO_RELEASE_API)
        .send()
        .await
        .context("Không kết nối được GitHub")?
        .error_for_status()
        .context("GitHub trả về lỗi khi tải thông tin release Deno")?;
    let json: serde_json::Value = resp
        .json()
        .await
        .context("Dữ liệu release Deno không hợp lệ")?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .trim_start_matches('v')
        .to_string();
    if tag.is_empty() {
        bail!("GitHub không trả về phiên bản Deno");
    }
    Ok(tag)
}

/// Tải và cài Deno vào thư mục `tools` (cùng chỗ với yt-dlp.exe).
///
/// Trả về phiên bản sau khi cài.
pub async fn install_deno(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<String> {
    paths::ensure_dirs()?;

    let (url, size, digest) = deno_asset().await?;

    let zip_path = paths::tools_dir().join("deno-build.zip");
    let max_bytes = if size > 0 { size } else { 200 * 1024 * 1024 };
    crate::ytdlp::download_file(
        &url,
        &zip_path,
        max_bytes,
        std::time::Duration::from_secs(600),
        progress,
    )
    .await
    .context("Tải bản dựng Deno thất bại")?;

    if let Err(e) = crate::ytdlp::verify_sha256(&zip_path, &digest).await {
        let _ = std::fs::remove_file(&zip_path);
        return Err(e).context("File Deno vừa tải không khớp SHA-256");
    }

    let target = managed_deno_path();
    let file = std::fs::File::open(&zip_path)
        .with_context(|| format!("Không mở được {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("File tải về không phải zip hợp lệ")?;

    let wanted = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "deno".into());
    let tmp_target = paths::tools_dir().join(format!("{wanted}.new"));

    let mut extracted = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().unwrap_or_default().to_string();
        let base = name.rsplit('/').next().unwrap_or_default();
        if base == wanted {
            let mut out = std::fs::File::create(&tmp_target)
                .with_context(|| format!("Không tạo được {}", tmp_target.display()))?;
            std::io::copy(&mut entry, &mut out)?;
            extracted = true;
            break;
        }
    }
    let _ = std::fs::remove_file(&zip_path);

    if !extracted {
        bail!("Không tìm thấy {wanted} trong file tải về");
    }

    // Chạy thử từ file tạm trước khi thay bản đang dùng.
    let ver = match version(&tmp_target).await {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_target);
            return Err(e).context("File Deno vừa tải không chạy được");
        }
    };
    crate::ytdlp::replace_file(&tmp_target, &target)?;
    Ok(ver)
}

/// Asset Deno mới nhất từ GitHub API: (url tải, dung lượng, digest SHA-256).
/// Thiếu digest thì coi như lỗi — không chạy file không kiểm chứng.
async fn deno_asset() -> Result<(String, u64, String)> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let resp = client
        .get(DENO_RELEASE_API)
        .send()
        .await
        .context("Không kết nối được GitHub")?
        .error_for_status()
        .context("GitHub trả về lỗi khi tải thông tin release Deno")?;
    let json: serde_json::Value = resp
        .json()
        .await
        .context("Dữ liệu release Deno không hợp lệ")?;
    let wanted = deno_asset_name();
    let asset = json
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets
                .iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(wanted))
        })
        .ok_or_else(|| anyhow::anyhow!("Không tìm thấy {wanted} trong release Deno"))?;
    let url = asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("Release Deno thiếu đường dẫn tải {wanted}"))?
        .to_string();
    let digest = asset
        .get("digest")
        .and_then(|v| v.as_str())
        .filter(|d| !d.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("Release Deno thiếu digest SHA-256 cho {wanted}"))?
        .to_string();
    let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    Ok((url, size, digest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_add_exe_on_windows() {
        let names = exe_names(JsRuntimeKind::Deno);
        if cfg!(target_os = "windows") {
            assert_eq!(names, vec!["deno.exe".to_string()]);
        } else {
            assert_eq!(names, vec!["deno".to_string()]);
        }
    }

    #[test]
    fn js_runtimes_arg_contains_name_and_path() {
        let rt = JsRuntime {
            kind: JsRuntimeKind::Deno,
            path: PathBuf::from("C:/tools/deno.exe"),
        };
        let arg = rt.js_runtimes_arg();
        assert!(arg.starts_with("deno:"), "{arg}");
        assert!(arg.contains("deno.exe"), "{arg}");
    }

    #[test]
    fn resolve_none_returns_nothing() {
        assert!(resolve(JsRuntimeChoice::None).is_none());
    }

    #[test]
    fn deno_asset_matches_platform() {
        let asset = deno_asset_name();
        assert!(asset.starts_with("deno-"), "{asset}");
        assert!(asset.ends_with(".zip"), "{asset}");
    }
}
