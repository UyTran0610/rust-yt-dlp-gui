//! Quản lý binary yt-dlp: tìm trong hệ thống, tải bản mới nhất từ GitHub, cập nhật.

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::paths;
use crate::settings::UpdateChannel;

const API_LATEST: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const API_NIGHTLY: &str = "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest";
const REPO_LABEL: &str = "yt-dlp/yt-dlp";
const REPO_LABEL_NIGHTLY: &str = "yt-dlp/yt-dlp-nightly-builds";

/// Client dùng chung cho các lệnh gọi API nhỏ (đọc release/sha/version):
/// giữ connection pool thay vì dựng TLS mới mỗi lần gọi.
pub(crate) fn api_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .connect_timeout(std::time::Duration::from_secs(15))
                .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
                .build()
                .unwrap_or_default()
        })
        .clone()
}

/// Client tải file lớn: không đặt tổng timeout (deadline riêng ở `download_file`).
pub(crate) fn download_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(15))
                .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
                .build()
                .unwrap_or_default()
        })
        .clone()
}

pub fn binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else {
        "yt-dlp"
    }
}

pub fn managed_path() -> PathBuf {
    paths::tools_dir().join(binary_name())
}

/// Tìm yt-dlp đã có sẵn: bản app quản lý trong thư mục `tools`, hoặc bản được
/// đặt cạnh file .exe (tiện khi chép sẵn theo app khi dùng bản portable).
pub fn find_existing() -> Option<PathBuf> {
    paths::find_tool_binary(binary_name())
}

/// Chạy `<tool> <arg>` và lấy dòng đầu của stdout (đã cắt khoảng trắng).
/// Dùng chung cho yt-dlp/ffmpeg/JS runtime: cùng một cách chạy thử và
/// cùng một giới hạn thời gian.
pub(crate) async fn first_line_version(path: &Path, arg: &str) -> Result<String> {
    let mut cmd = Command::new(path);
    cmd.arg(arg);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    crate::proc::hide_console_async(&mut cmd);
    let child = cmd
        .spawn()
        .with_context(|| format!("Không chạy được {}", path.display()))?;
    let pid = child.id();
    // Không kill_on_drop: guard dưới đây diệt cả cây khi future bị huỷ, còn
    // kill_on_drop sẽ giết cha trước khi taskkill kịp tìm thấy PID.
    let mut guard = crate::proc::KillTreeOnDrop::new(pid);
    let out = tokio::select! {
        res = child.wait_with_output() => {
            res.with_context(|| format!("Không chạy được {}", path.display()))?
        }
        _ = tokio::time::sleep(std::time::Duration::from_secs(15)) => {
            if let Some(pid) = pid {
                crate::proc::kill_tree_async(pid).await;
            }
            guard.disarm();
            bail!("{} không phản hồi trong 15 giây", path.display());
        }
    };
    guard.disarm();
    if !out.status.success() {
        bail!("{} thoát với lỗi khi đọc phiên bản", path.display());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().next().unwrap_or_default().trim().to_string())
}

/// Kiểm SHA-256 của file zip vừa tải rồi trích đúng exe theo tên file
/// gốc (khớp theo phần tử cuối của đường dẫn trong zip) vào
/// `tools\<exe>.new`. Xoá file zip ở mọi kết quả. Trả về đường dẫn file
/// tạm để người gọi chạy thử rồi thay bản đang dùng bằng `replace_file`.
pub(crate) async fn verify_and_extract_exe(
    zip_path: &Path,
    digest: &str,
    exe_name: &str,
) -> Result<PathBuf> {
    if let Err(e) = verify_sha256(zip_path, digest).await {
        let _ = std::fs::remove_file(zip_path);
        return Err(e).context("File vừa tải không khớp SHA-256");
    }
    // Giải nén đồng bộ (ffmpeg ~114MB) phải chạy ở blocking pool, không chặn worker của tokio.
    let zip_path = zip_path.to_path_buf();
    let exe_name = exe_name.to_string();
    tokio::task::spawn_blocking(move || extract_exe_sync(&zip_path, &exe_name))
        .await
        .context("Luồng giải nén bị huỷ")?
}

/// Tải zip công cụ về `tools\<zip_name>`, kiểm SHA-256 rồi trích exe vào
/// `tools\<exe_name>.new`. Dùng chung cho ffmpeg/Deno để hai luồng cài
/// không lệch nhau ở khâu tải-kiểm-giải nén; người gọi tự chạy thử và
/// thay bản đang dùng bằng `replace_file`.
pub(crate) async fn download_verify_extract(
    url: &str,
    digest: &str,
    zip_name: &str,
    exe_name: &str,
    max_bytes: u64,
    total_timeout: std::time::Duration,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<PathBuf> {
    let zip_path = paths::tools_dir().join(zip_name);
    download_file(url, &zip_path, max_bytes, total_timeout, progress).await?;
    verify_and_extract_exe(&zip_path, digest, exe_name).await
}

/// Trần dung lượng đã giải nén của một exe trong zip công cụ: zip tải về
/// đã bị chặn theo dung lượng nén, nhưng entry vẫn nở ra không giới hạn.
const MAX_EXTRACTED_EXE_BYTES: u64 = 512 * 1024 * 1024;

fn extract_exe_sync(zip_path: &Path, exe_name: &str) -> Result<PathBuf> {
    extract_exe_capped(zip_path, exe_name, MAX_EXTRACTED_EXE_BYTES)
}

fn extract_exe_capped(zip_path: &Path, exe_name: &str, max_bytes: u64) -> Result<PathBuf> {
    use std::io::Read as _;
    let tmp_target = paths::tools_dir().join(format!("{exe_name}.new"));
    // Zip lỗi giữa chừng (thiếu exe, hỏng) vẫn phải xoá zip đã tải và file
    // `.new` dở dang — mỗi lỗi sớm trước đây để lại zip ~114 MB trong tools\.
    let result = (|| -> Result<PathBuf> {
        let file = std::fs::File::open(zip_path)
            .with_context(|| format!("Không mở được {}", zip_path.display()))?;
        let mut archive =
            zip::ZipArchive::new(file).context("File tải về không phải zip hợp lệ")?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().unwrap_or_default().to_string();
            let base = name.rsplit('/').next().unwrap_or_default();
            if base == exe_name {
                if entry.size() > max_bytes {
                    bail!(
                        "File {exe_name} trong zip quá lớn ({} byte, giới hạn {max_bytes} byte)",
                        entry.size()
                    );
                }
                let mut out = std::fs::File::create(&tmp_target)
                    .with_context(|| format!("Không tạo được {}", tmp_target.display()))?;
                // Header zip có thể khai nhỏ hơn thực: đọc qua `take` để
                // trần vẫn đúng với số byte thật ghi xuống đĩa.
                let copied = std::io::copy(&mut entry.by_ref().take(max_bytes + 1), &mut out)?;
                if copied > max_bytes {
                    bail!("File {exe_name} trong zip quá lớn (giới hạn {max_bytes} byte)");
                }
                return Ok(tmp_target.clone());
            }
        }
        bail!("Không tìm thấy {exe_name} trong file tải về")
    })();
    let _ = std::fs::remove_file(zip_path);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_target);
    }
    result
}

pub async fn version(path: &Path) -> Result<String> {
    let text = first_line_version(path, "--version").await?;
    if text.is_empty() {
        bail!("yt-dlp không trả về phiên bản");
    }
    Ok(text)
}

#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    /// Dung lượng asset theo GitHub API (0 nếu thiếu).
    pub size: u64,
    /// Digest asset, ví dụ "sha256:abc...". Thiếu digest thì không cài.
    pub digest: String,
}

/// Tải JSON một release GitHub — dùng chung cho yt-dlp/Deno/ffmpeg dự phòng
/// để ba nơi không tự viết lại việc gọi API và bóc asset.
pub(crate) async fn github_release_json(api_url: &str) -> Result<serde_json::Value> {
    let client = api_client();
    let resp = client
        .get(api_url)
        .send()
        .await
        .context("Không kết nối được GitHub")?
        .error_for_status()
        .context("GitHub trả về lỗi khi tải thông tin release")?;
    let json: serde_json::Value = resp.json().await.context("Dữ liệu release không hợp lệ")?;
    Ok(json)
}

/// Thông tin một asset đã bóc sẵn: tên, URL tải, dung lượng, digest.
#[derive(Debug, Clone)]
pub(crate) struct AssetInfo {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub digest: String,
}

/// Tìm asset theo đúng tên trong JSON release.
pub(crate) fn find_asset<'a>(json: &'a serde_json::Value, wanted: &str) -> Result<&'a serde_json::Value> {
    json.get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets
                .iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(wanted))
        })
        .ok_or_else(|| anyhow!("Không tìm thấy {wanted} trong release"))
}

/// Bóc (url, dung lượng, digest) từ một asset. Thiếu digest thì lỗi —
/// không chạy file không kiểm chứng được.
pub(crate) fn asset_with_digest(asset: &serde_json::Value) -> Result<AssetInfo> {
    let name = asset
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let url = asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| anyhow!("Release thiếu đường dẫn tải {name}"))?
        .to_string();
    let digest = asset
        .get("digest")
        .and_then(|v| v.as_str())
        .filter(|d| !d.trim().is_empty())
        .ok_or_else(|| anyhow!("Release thiếu digest SHA-256 cho {name}"))?
        .to_string();
    let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    Ok(AssetInfo {
        name,
        url,
        size,
        digest,
    })
}

pub async fn latest_release(channel: UpdateChannel) -> Result<Release> {
    let api = match channel {
        UpdateChannel::Stable => API_LATEST,
        UpdateChannel::Nightly => API_NIGHTLY,
    };
    let json = github_release_json(api).await?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let wanted = binary_name();
    let asset = find_asset(&json, wanted)
        .map_err(|e| e.context(format!("Không tìm thấy binary yt-dlp trong release {tag}")))?;
    let info = asset_with_digest(asset)?;
    Ok(Release {
        tag: tag.clone(),
        asset_name: if info.name.is_empty() {
            wanted.to_string()
        } else {
            info.name
        },
        download_url: info.url,
        size: info.size,
        digest: info.digest,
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
///
/// `max_bytes` chặn luồng vô hạn ghi đầy đĩa; `total_timeout` chặn server
/// nhỏ giọt mỗi chunk một ít. Lỗi giữa chừng xoá file dở dang ở đích.
pub async fn download_file(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    total_timeout: std::time::Duration,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<u64> {
    let client = download_client();
    let mut resp = client
        .get(url)
        .send()
        .await
        .context("Không tải được file")?
        .error_for_status()
        .with_context(|| format!("Tải thất bại: {url}"))?;

    let total = resp.content_length().unwrap_or(0);
    if total > max_bytes && max_bytes > 0 {
        bail!("File tải về quá lớn ({total} byte, giới hạn {max_bytes})");
    }
    let mut file = tokio::fs::File::create(dest)
        .await
        .with_context(|| format!("Không tạo được file {}", dest.display()))?;
    let deadline = tokio::time::Instant::now() + total_timeout;
    let mut written: u64 = 0;

    let result: Result<()> = async {
        loop {
            if tokio::time::Instant::now() >= deadline {
                bail!("Quá thời gian tải file ({timeout_secs} giây)", timeout_secs = total_timeout.as_secs());
            }
            let chunk = tokio::time::timeout(std::time::Duration::from_secs(60), resp.chunk())
                .await
                .map_err(|_| anyhow!("Quá 60 giây không nhận được dữ liệu khi tải file"))?
                .context("Lỗi khi tải dữ liệu")?;
            let Some(chunk) = chunk else { break };
            written += chunk.len() as u64;
            if max_bytes > 0 && written > max_bytes {
                bail!("File tải về quá lớn (giới hạn {max_bytes} byte)");
            }
            file.write_all(&chunk).await?;
            if let Some(tx) = progress {
                let _ = tx.send((written, total));
            }
        }
        file.flush().await?;
        Ok(())
    }
    .await;
    if let Err(e) = result {
        drop(file);
        let _ = tokio::fs::remove_file(dest).await;
        return Err(e);
    }
    Ok(written)
}

/// Phải gọi trước khi chạy thử file vừa tải.
pub(crate) async fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    let expected = expected
        .trim()
        .strip_prefix("sha256:")
        .unwrap_or_else(|| expected.trim())
        .to_ascii_lowercase();
    let mut file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("Không mở được {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if actual != expected {
        bail!("File tải về không khớp SHA-256 nhà phát hành (đã tải: {actual})");
    }
    Ok(())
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
                "Không ghi đè được {}. Hãy đóng app hoặc tắt tiến trình yt-dlp đang chạy",
                target.display()
            )
        })?;
    }

    if std::fs::rename(new_path, target).is_err() {
        if backed_up {
            let _ = std::fs::rename(&backup, target);
        }
        bail!("Không cài được file mới: {}", target.display());
    }
    if backed_up {
        let _ = std::fs::remove_file(&backup);
    }
    Ok(())
}

/// Trả về phiên bản sau khi cập nhật.
pub async fn install_latest(
    channel: UpdateChannel,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
) -> Result<String> {
    paths::ensure_dirs()?;
    let release = latest_release(channel).await?;
    let target = managed_path();
    let tmp = paths::tools_dir().join(format!("{}.new", binary_name()));

    // Trần cao hơn dung lượng GitHub báo một chút: Content-Length từ CDN có
    // thể lệch vài byte, không nên vì thế bỏ cả file tải về.
    let max_bytes = if release.size > 0 {
        release.size + release.size / 10
    } else {
        100 * 1024 * 1024
    };
    download_file(
        &release.download_url,
        &tmp,
        max_bytes,
        std::time::Duration::from_secs(600),
        progress,
    )
    .await
    .with_context(|| format!("Tải {} thất bại", release.asset_name))?;

    if let Err(e) = verify_sha256(&tmp, &release.digest).await {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).context("File yt-dlp vừa tải không khớp SHA-256");
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verify_sha256_accepts_matching_and_rejects_other() {
        let path = std::env::temp_dir().join("rust-yt-dlp-gui-sha-test.bin");
        tokio::fs::write(&path, b"abc").await.unwrap();
        // SHA-256("abc") cố định theo chuẩn.
        verify_sha256(
            &path,
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )
        .await
        .unwrap();
        assert!(verify_sha256(&path, &"0".repeat(64)).await.is_err());
        let _ = tokio::fs::remove_file(&path).await;
    }

    #[test]
    fn asset_with_digest_extracts_url_size_and_requires_digest() {
        let json = serde_json::json!({
            "tag_name": "v1",
            "assets": [
                {"name": "khac.zip", "browser_download_url": "https://x/k", "size": 1, "digest": "sha256:a"},
                {"name": "dung.zip", "browser_download_url": "https://x/d", "size": 42, "digest": "sha256:b"}
            ]
        });
        let info = asset_with_digest(find_asset(&json, "dung.zip").unwrap()).unwrap();
        assert_eq!(info.url, "https://x/d");
        assert_eq!(info.size, 42);
        assert_eq!(info.digest, "sha256:b");
        assert!(find_asset(&json, "khong-co.zip").is_err());
        let no_digest = serde_json::json!({"name": "x.zip", "browser_download_url": "https://x/x"});
        assert!(asset_with_digest(&no_digest).is_err());
    }

    fn replace_fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-replace-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (dir.clone(), dir.join("yt-dlp.exe.new"), dir.join("yt-dlp.exe"))
    }

    #[test]
    fn replace_file_installs_when_target_missing() {
        let (dir, new, target) = replace_fixture("missing");
        std::fs::write(&new, b"new").unwrap();
        replace_file(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(!new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_file_replaces_existing_and_removes_backup() {
        let (dir, new, target) = replace_fixture("existing");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&new, b"new2").unwrap();
        replace_file(&new, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new2");
        assert!(!new.exists());
        assert!(!target.with_file_name("yt-dlp.exe.old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Máy chủ HTTP tối giản phục vụ đúng một body cố định.
    async fn serve_once(body: &'static [u8]) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(body).await;
            }
        });
        format!("http://{addr}/file")
    }

    fn download_fixture(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-download-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("out.bin");
        (dir, dest)
    }

    #[test]
    fn extract_exe_sync_removes_zip_on_bad_archive() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-extract-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("ffmpeg-build.zip");
        std::fs::write(&zip_path, b"not a zip").unwrap();
        assert!(extract_exe_sync(&zip_path, "ffmpeg.exe").is_err());
        assert!(!zip_path.exists(), "zip hỏng phải bị xoá");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_exe_capped_rejects_oversized_entry_and_removes_zip() {
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-extract-cap-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("ffmpeg-build.zip");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer.start_file("ffmpeg.exe", opts).unwrap();
            writer.write_all(b"0123456789").unwrap();
            writer.finish().unwrap();
        }
        assert!(extract_exe_capped(&zip_path, "ffmpeg.exe", 4).is_err());
        assert!(!zip_path.exists(), "zip quá cỡ phải bị xoá");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_file_rejects_body_over_cap_and_removes_dest() {
        let url = serve_once(b"0123456789").await;
        let (dir, dest) = download_fixture("over-cap");
        let result = download_file(
            &url,
            &dest,
            4,
            std::time::Duration::from_secs(30),
            None,
        )
        .await;
        assert!(result.is_err());
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_file_writes_body_under_cap() {
        let url = serve_once(b"abc").await;
        let (dir, dest) = download_fixture("under-cap");
        let written = download_file(
            &url,
            &dest,
            100,
            std::time::Duration::from_secs(30),
            None,
        )
        .await
        .unwrap();
        assert_eq!(written, 3);
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"abc");
        let _ = std::fs::remove_dir_all(&dir);
    }
}