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
use std::sync::{Mutex, OnceLock};

use crate::i18n::Lang;
use crate::paths;
use crate::settings::JsRuntimeChoice;

const DENO_RELEASE_API: &str = "https://api.github.com/repos/denoland/deno/releases/latest";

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

/// Đường dẫn tới bản Deno do app quản lý (cùng thư mục `tools` với yt-dlp.exe).
pub fn managed_deno_path() -> PathBuf {
    paths::tools_dir().join(exe_names(JsRuntimeKind::Deno)[0].clone())
}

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

/// Kết quả dò gần nhất theo lựa chọn. Mỗi lần probe/tải đều dò lại PATH:
/// PATH có ổ mạng chết thì mỗi lần dò treo tới timeout của OS trên worker
/// async. Cache 30 giây đủ cắt đợt dò hàng trăm thẻ; cài Deno xong
/// (`install_deno`) xoá cache để khỏi chờ hết hạn.
struct ResolveCache {
    choice: JsRuntimeChoice,
    at: std::time::Instant,
    value: Option<JsRuntime>,
}

fn resolve_cache() -> &'static Mutex<Option<ResolveCache>> {
    static CACHE: OnceLock<Mutex<Option<ResolveCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn clear_resolve_cache() {
    if let Ok(mut cache) = resolve_cache().lock() {
        *cache = None;
    }
}

/// `Auto` dò theo thứ tự ưu tiên của yt-dlp; `None` không dùng runtime nào.
pub fn resolve(choice: JsRuntimeChoice) -> Option<JsRuntime> {
    if let Ok(cache) = resolve_cache().lock() {
        if let Some(entry) = cache.as_ref() {
            if entry.choice == choice
                && entry.at.elapsed() < std::time::Duration::from_secs(30)
            {
                return entry.value.clone();
            }
        }
    }
    let kinds: &[JsRuntimeKind] = match choice {
        JsRuntimeChoice::None => &[],
        JsRuntimeChoice::Deno => &[JsRuntimeKind::Deno],
        JsRuntimeChoice::Node => &[JsRuntimeKind::Node],
        JsRuntimeChoice::Auto => &PRIORITY,
    };
    let mut found = None;
    for kind in kinds {
        if let Some(path) = find_kind(*kind) {
            found = Some(JsRuntime {
                kind: *kind,
                path,
            });
            break;
        }
    }
    if let Ok(mut cache) = resolve_cache().lock() {
        *cache = Some(ResolveCache {
            choice,
            at: std::time::Instant::now(),
            value: found.clone(),
        });
    }
    found
}

/// Đọc phiên bản của một JS runtime (ví dụ "deno 2.9.8").
pub async fn version(path: &Path, lang: Lang) -> Result<String> {
    let first = crate::ytdlp::first_line_version(path, "--version", lang).await?;
    if first.is_empty() {
        bail!("{}", lang.strings().js_no_version);
    }
    Ok(first)
}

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

pub async fn latest_version(lang: Lang) -> Result<String> {
    let json = crate::ytdlp::github_release_json(DENO_RELEASE_API, lang).await?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .trim_start_matches('v')
        .to_string();
    if tag.is_empty() {
        bail!("{}", lang.strings().deno_github_no_version);
    }
    Ok(tag)
}

/// Trả về phiên bản sau khi cài.
pub async fn install_deno(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<String> {
    paths::ensure_dirs()?;

    let (url, size, digest) = deno_asset(lang).await?;

    // Trần cao hơn dung lượng GitHub báo một chút, như đường yt-dlp.
    let max_bytes = if size > 0 {
        size + size / 10
    } else {
        200 * 1024 * 1024
    };

    let target = managed_deno_path();
    let wanted = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "deno".into());
    let tmp_target = crate::ytdlp::download_verify_extract(
        &url,
        &digest,
        "deno-build.zip",
        &wanted,
        max_bytes,
        // Không hạn tổng: chỉ còn hạn đứng sóng 60s/chunk (xem download_file).
        std::time::Duration::ZERO,
        progress,
        lang,
    )
    .await
    .context(lang.strings().deno_build_download_failed)?;

    // Chạy thử từ file tạm trước khi thay bản đang dùng.
    let ver = match version(&tmp_target, lang).await {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_target);
            return Err(e).context(lang.strings().deno_downloaded_unrunnable);
        }
    };
    crate::ytdlp::replace_file(&tmp_target, &target, lang)?;
    // Runtime vừa xuất hiện: bỏ cache dò cũ để lượt tải/probe kế tiếp thấy ngay.
    clear_resolve_cache();
    Ok(ver)
}

/// Asset Deno mới nhất từ GitHub API: (url tải, dung lượng, digest SHA-256).
/// Thiếu digest thì coi như lỗi — không chạy file không kiểm chứng.
async fn deno_asset(lang: Lang) -> Result<(String, u64, String)> {
    let json = crate::ytdlp::github_release_json(DENO_RELEASE_API, lang).await?;
    let asset = crate::ytdlp::find_asset(&json, deno_asset_name(), lang)
        .map_err(|e| e.context(lang.strings().deno_asset_not_found))?;
    let info = crate::ytdlp::asset_with_digest(asset, lang)?;
    Ok((info.url, info.size, info.digest))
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
        // Ghim đúng tên asset Deno phát hành theo từng nền tảng/arch.
        let expected = if cfg!(target_os = "windows") {
            if cfg!(target_arch = "aarch64") {
                "deno-aarch64-pc-windows-msvc.zip"
            } else {
                "deno-x86_64-pc-windows-msvc.zip"
            }
        } else if cfg!(target_os = "macos") {
            if cfg!(target_arch = "aarch64") {
                "deno-aarch64-apple-darwin.zip"
            } else {
                "deno-x86_64-apple-darwin.zip"
            }
        } else if cfg!(target_arch = "aarch64") {
            "deno-aarch64-unknown-linux-gnu.zip"
        } else {
            "deno-x86_64-unknown-linux-gnu.zip"
        };
        assert_eq!(asset, expected);
    }
}
