//! Quản lý binary yt-dlp: tìm trong hệ thống, tải bản mới nhất từ GitHub, cập nhật.

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::i18n::Lang;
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
pub(crate) async fn first_line_version(path: &Path, arg: &str, lang: Lang) -> Result<String> {
    // Chỉ cần dòng đầu: chặn output để binary hỏng trên PATH không bơm hàng
    // GB vào RAM trước khi hết hạn 15 giây.
    const MAX_OUTPUT: usize = 8 * 1024;
    let mut cmd = Command::new(path);
    cmd.arg(arg);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    crate::proc::hide_console_async(&mut cmd);
    let mut child = cmd
        .spawn()
        .with_context(|| lang.cannot_run(path.display()))?;
    let pid = child.id();
    // Không kill_on_drop: guard dưới đây diệt cả cây khi future bị huỷ, còn
    // kill_on_drop sẽ giết cha trước khi taskkill kịp tìm thấy PID.
    let mut guard = crate::proc::KillTreeOnDrop::new(pid);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    // stderr chỉ để tiến trình khỏi nghẽn ống; nội dung không dùng.
    let drain_stderr = tokio::spawn(async move {
        if let Some(mut pipe) = stderr {
            let mut chunk = [0u8; 8192];
            while !matches!(pipe.read(&mut chunk).await, Ok(0) | Err(_)) {}
        }
    });
    let out = tokio::time::timeout(std::time::Duration::from_secs(15), async move {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout {
            pipe.take(MAX_OUTPUT as u64 + 1)
                .read_to_end(&mut buf)
                .await?;
        }
        if buf.len() > MAX_OUTPUT {
            bail!("{}", lang.tool_output_too_big(path.display()));
        }
        let status = child
            .wait()
            .await
            .with_context(|| lang.cannot_run(path.display()))?;
        let _ = drain_stderr.await;
        Ok::<_, anyhow::Error>((buf, status))
    })
    .await;
    let (buf, status) = match out {
        Ok(res) => res?,
        Err(_) => {
            if let Some(pid) = pid {
                crate::proc::kill_tree_async(pid).await;
            }
            guard.disarm();
            bail!("{}", lang.tool_no_response_15(path.display()));
        }
    };
    guard.disarm();
    if !status.success() {
        bail!("{}", lang.tool_exit_error_version(path.display()));
    }
    let text = String::from_utf8_lossy(&buf);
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
    lang: Lang,
) -> Result<PathBuf> {
    if let Err(e) = verify_sha256(zip_path, digest, lang).await {
        let _ = std::fs::remove_file(zip_path);
        return Err(e).context(lang.strings().downloaded_sha_mismatch);
    }
    // Giải nén đồng bộ (ffmpeg ~114MB) phải chạy ở blocking pool, không chặn worker của tokio.
    let zip_path = zip_path.to_path_buf();
    let exe_name = exe_name.to_string();
    tokio::task::spawn_blocking(move || {
        extract_exe_capped(&zip_path, &exe_name, MAX_EXTRACTED_EXE_BYTES, lang)
    })
        .await
        .context(lang.strings().extract_stream_cancelled)?
}

/// Tải zip công cụ về `tools\<zip_name>`, kiểm SHA-256 rồi trích exe vào
/// `tools\<exe_name>.new`. Dùng chung cho ffmpeg/Deno để hai luồng cài
/// không lệch nhau ở khâu tải-kiểm-giải nén; người gọi tự chạy thử và
/// thay bản đang dùng bằng `replace_file`.
/// Mười ký tự đầu của SHA-256 đã lọc ký tự lạ: hậu tố tên file tải dở để phần
/// nối tiếp bằng `Range` chỉ nối vào đúng bản đang tải. Thiếu nó, bản dự phòng
/// (ffmpeg BtbN) nối tiếp phần dở của bản chính (gyan.dev) thành file hỏng
/// rồi trật SHA-256 — đúng lúc cần đường dự phòng nhất.
fn digest_tag(digest: &str) -> String {
    let trimmed = digest.trim();
    let hex = trimmed.strip_prefix("sha256:").unwrap_or(trimmed);
    hex.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(10)
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn download_verify_extract(
    url: &str,
    digest: &str,
    zip_name: &str,
    exe_name: &str,
    max_bytes: u64,
    total_timeout: std::time::Duration,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<PathBuf> {
    // Tên zip theo pid + thẻ digest: GUI và ytdlp-check có thể cài cùng một
    // công cụ song song (CLI chỉ giữ khoá phiên, xem
    // `SessionLock::session_only`) — tên cố định sẽ bị hai tiến trình ghi
    // cùng một file. Thẻ digest tách phần dở của hai bản khác nhau.
    let tag = digest_tag(digest);
    let suffix = if tag.is_empty() {
        std::process::id().to_string()
    } else {
        format!("{}-{tag}", std::process::id())
    };
    let pid_zip = match zip_name.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}-{suffix}.{ext}"),
        None => format!("{zip_name}-{suffix}"),
    };
    let zip_path = paths::tools_dir().join(pid_zip);
    download_file(url, &zip_path, max_bytes, total_timeout, progress, lang).await?;
    verify_and_extract_exe(&zip_path, digest, exe_name, lang).await
}

/// Trần dung lượng đã giải nén của một exe trong zip công cụ: zip tải về
/// đã bị chặn theo dung lượng nén, nhưng entry vẫn nở ra không giới hạn.
const MAX_EXTRACTED_EXE_BYTES: u64 = 512 * 1024 * 1024;

fn extract_exe_capped(zip_path: &Path, exe_name: &str, max_bytes: u64, lang: Lang) -> Result<PathBuf> {
    use std::io::Read as _;
    // Theo pid như zip ở `download_verify_extract`: GUI và CLI cài song song
    // không ghi đè cùng một file `.new`.
    let tmp_target =
        paths::tools_dir().join(format!("{exe_name}.{}.new", std::process::id()));
    // Zip lỗi giữa chừng (thiếu exe, hỏng) vẫn phải xoá zip đã tải và file
    // `.new` dở dang — mỗi lỗi sớm trước đây để lại zip ~114 MB trong tools\.
    let result = (|| -> Result<PathBuf> {
        let file = std::fs::File::open(zip_path)
            .with_context(|| lang.cannot_open(zip_path.display()))?;
        let mut archive =
            zip::ZipArchive::new(file).context(lang.strings().invalid_zip)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let name = entry.name().unwrap_or_default().to_string();
            let base = name.rsplit('/').next().unwrap_or_default();
            if base == exe_name {
                if entry.size() > max_bytes {
                    bail!(
                        "{}",
                        lang.zip_entry_too_big(exe_name, entry.size(), max_bytes)
                    );
                }
                let mut out = std::fs::File::create(&tmp_target)
                    .with_context(|| lang.cannot_create(tmp_target.display()))?;
                // Header zip có thể khai nhỏ hơn thực: đọc qua `take` để
                // trần vẫn đúng với số byte thật ghi xuống đĩa.
                let copied = std::io::copy(&mut entry.by_ref().take(max_bytes + 1), &mut out)?;
                if copied > max_bytes {
                    bail!("{}", lang.zip_entry_too_big_limit(exe_name, max_bytes));
                }
                return Ok(tmp_target.clone());
            }
        }
        bail!("{}", lang.exe_not_in_download(exe_name))
    })();
    let _ = std::fs::remove_file(zip_path);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_target);
    }
    result
}

pub async fn version(path: &Path, lang: Lang) -> Result<String> {
    let text = first_line_version(path, "--version", lang).await?;
    if text.is_empty() {
        bail!("{}", lang.strings().ytdlp_no_version);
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
pub(crate) async fn github_release_json(api_url: &str, lang: Lang) -> Result<serde_json::Value> {
    let client = api_client();
    let resp = client
        .get(api_url)
        .send()
        .await
        .context(lang.strings().github_unreachable)?
        .error_for_status()
        .context(lang.strings().github_release_error)?;
    let json: serde_json::Value = resp.json().await.context(lang.strings().release_data_invalid)?;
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
pub(crate) fn find_asset<'a>(json: &'a serde_json::Value, wanted: &str, lang: Lang) -> Result<&'a serde_json::Value> {
    json.get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets
                .iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(wanted))
        })
        .ok_or_else(|| anyhow!("{}", lang.asset_not_found(wanted)))
}

/// Bóc (url, dung lượng, digest) từ một asset. Thiếu digest thì lỗi —
/// không chạy file không kiểm chứng được.
pub(crate) fn asset_with_digest(asset: &serde_json::Value, lang: Lang) -> Result<AssetInfo> {
    let name = asset
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let url = asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| anyhow!("{}", lang.release_missing_url(&name)))?
        .to_string();
    let digest = asset
        .get("digest")
        .and_then(|v| v.as_str())
        .filter(|d| !d.trim().is_empty())
        .ok_or_else(|| anyhow!("{}", lang.release_missing_digest(&name)))?
        .to_string();
    let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    Ok(AssetInfo {
        name,
        url,
        size,
        digest,
    })
}

/// Endpoint release của từng kênh cập nhật yt-dlp.
pub(crate) fn release_api_url(channel: UpdateChannel) -> &'static str {
    match channel {
        UpdateChannel::Stable => API_LATEST,
        UpdateChannel::Nightly => API_NIGHTLY,
    }
}

pub async fn latest_release(channel: UpdateChannel, lang: Lang) -> Result<Release> {
    let api = release_api_url(channel);
    let json = github_release_json(api, lang).await?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let wanted = binary_name();
    let asset = find_asset(&json, wanted, lang)
        .map_err(|e| e.context(lang.ytdlp_binary_not_in_release(&tag)))?;
    let info = asset_with_digest(asset, lang)?;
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
pub async fn latest_version(channel: UpdateChannel, lang: Lang) -> Result<String> {
    let release = latest_release(channel, lang).await?;
    if release.tag.trim().is_empty() {
        bail!("{}", lang.strings().github_no_version);
    }
    Ok(release.tag.trim().to_string())
}

/// Tải một URL về file, báo cáo tiến trình (bytes đã tải / tổng).
///
/// `max_bytes` chặn luồng vô hạn ghi đầy đĩa. `total_timeout` bằng ZERO
/// nghĩa là không có hạn tổng — chỉ còn hạn đứng sóng 60 giây từng chunk
/// và hạn tiến triển (mỗi 60 giây phải thêm 256KB): bản cài công cụ lớn
/// (ffmpeg ~114 MB) tải chậm không được bị cắt giữa chừng chỉ vì tổng
/// thời gian dài, nhưng tải nhỏ giọt vô hạn thì dừng.
///
/// Lỗi giữa chừng giữ lại file dở dang ở đích để lần tải sau nối tiếp bằng
/// `Range`. File nối sai (đổi bản giữa chừng) sẽ bị kiểm SHA-256 loại ở
/// bước sau và chỉ khi đó mới bị xoá.
pub async fn download_file(
    url: &str,
    dest: &Path,
    max_bytes: u64,
    total_timeout: std::time::Duration,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<u64> {
    let client = download_client();
    let mut start = tokio::fs::metadata(dest).await.map(|m| m.len()).unwrap_or(0);
    if max_bytes > 0 && start > max_bytes {
        // File dở dang của lần thử khác bản: giữ lại chỉ làm lần này hỏng.
        let _ = tokio::fs::remove_file(dest).await;
        start = 0;
    }
    let mut request = client.get(url);
    if start > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={start}-"));
    }
    let resp = request
        .send()
        .await
        .context(lang.strings().file_download_failed_plain)?;
    // 416 với điểm nối > 0: file ở đích đã đủ trọn vẹn lần trước.
    if start > 0 && resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        return Ok(start);
    }
    let mut resp = resp
        .error_for_status()
        .with_context(|| lang.download_url_failed(url))?;

    let append = start > 0 && resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let mut total = if append {
        start + resp.content_length().unwrap_or(0)
    } else {
        resp.content_length().unwrap_or(0)
    };
    if append {
        let content_range = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok());
        // Proxy/CDN trả slice khác điểm đã có: nối vào là hỏng file, chỉ lộ
        // ra ở bước kiểm SHA-256. Bỏ phần dở rồi tải lại từ đầu.
        let range_start = content_range
            .and_then(|v| v.strip_prefix("bytes "))
            .and_then(|v| v.split_once('-'))
            .and_then(|(s, _)| s.parse::<u64>().ok());
        // Content-Range: bytes <start>-<end>/<total> cho tổng chính xác kể
        // cả khi server không gửi Content-Length phần còn lại.
        let range_total = content_range
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|n| *n > 0);
        if range_start.is_some_and(|s| s != start) {
            drop(resp);
            // Xoá không được (file bị khoá): dừng thay vì tải lại từ đầu —
            // file cũ còn nguyên sẽ gửi lại cùng Range sai và lặp vô hạn.
            tokio::fs::remove_file(dest)
                .await
                .with_context(|| lang.cannot_create_file(dest.display()))?;
            return Box::pin(download_file(url, dest, max_bytes, total_timeout, progress, lang)).await;
        }
        if let Some(range) = range_total {
            total = range;
        }
    }
    if total > max_bytes && max_bytes > 0 {
        bail!("{}", lang.downloaded_too_big(total, max_bytes));
    }
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .append(append)
        .truncate(!append)
        .open(dest)
        .await
        .with_context(|| lang.cannot_create_file(dest.display()))?;
    let deadline = if total_timeout.is_zero() {
        None
    } else {
        Some(tokio::time::Instant::now() + total_timeout)
    };
    let mut written: u64 = if append { start } else { 0 };
    if append {
        if let Some(tx) = progress {
            let _ = tx.send((written, total));
        }
    }

    let mut stall_since = tokio::time::Instant::now();
    let mut stall_mark = written;
    let result: Result<()> = async {
        loop {
            if let Some(deadline) = deadline {
                if tokio::time::Instant::now() >= deadline {
                    bail!("{}", lang.download_timed_out(total_timeout.as_secs()));
                }
            }
            // Tải nhỏ giọt (1 byte/59s) lách timeout đứng sóng theo chunk:
            // mỗi 60s phải thêm ít nhất 256KB, không thì coi như treo.
            // File dở được giữ lại để lần sau tải tiếp (nhánh Err ở dưới).
            if stall_since.elapsed() >= std::time::Duration::from_secs(60) {
                if written - stall_mark >= 256 * 1024 {
                    stall_mark = written;
                    stall_since = tokio::time::Instant::now();
                } else {
                    bail!("{}", lang.strings().download_stalled_60);
                }
            }
            let chunk = tokio::time::timeout(std::time::Duration::from_secs(60), resp.chunk())
                .await
                .map_err(|_| anyhow!("{}", lang.strings().download_stalled_60))?
                .context(lang.strings().download_data_error)?;
            let Some(chunk) = chunk else { break };
            written += chunk.len() as u64;
            if max_bytes > 0 && written > max_bytes {
                bail!("{}", lang.downloaded_too_big_limit(max_bytes));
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
        // Giữ file dở dang: lần tải sau nối tiếp từ đúng điểm này.
        drop(file);
        return Err(e);
    }
    Ok(written)
}

/// Phải gọi trước khi chạy thử file vừa tải.
pub(crate) async fn verify_sha256(path: &Path, expected: &str, lang: Lang) -> Result<()> {
    let expected = expected
        .trim()
        .strip_prefix("sha256:")
        .unwrap_or_else(|| expected.trim())
        .to_ascii_lowercase();
    let mut file = tokio::fs::File::open(path)
        .await
        .with_context(|| lang.cannot_open(path.display()))?;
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
        bail!("{}", lang.publisher_sha_mismatch(&actual));
    }
    Ok(())
}

/// Xoá rác cài công cụ sót trong `tools\`: file dự phòng `<tên>.<pid>.old`,
/// file tải dở `<tên>.<pid>.new`, và zip tải dở `<tên>-<pid>.zip`.
///
/// Best-effort: file đang chạy không xoá được sẽ được lần sau thử lại — tên
/// duy nhất theo pid khiến nó không cản lần cài sau.
pub(crate) fn cleanup_stale_backups() {
    cleanup_stale_backups_in(&paths::tools_dir(), std::time::Duration::from_secs(120));
}

fn cleanup_stale_backups_in(dir: &Path, max_age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    // Hậu tố `<pid>` hoặc `<pid>-<digest-tag>` (file tải dở từ đợt đổi bản).
    let pid_suffix = |stem: &str, sep: char| {
        stem.rsplit_once(sep)
            .map(|(_, pid)| {
                let digits = pid.split_once('-').map(|(d, _)| d).unwrap_or(pid);
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            })
            .unwrap_or(false)
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let backup = name
            .strip_suffix(".old")
            .filter(|stem| pid_suffix(stem, '.'));
        let partial = name
            .strip_suffix(".new")
            .is_some_and(|stem| pid_suffix(stem, '.'));
        // Zip dở mang thẻ digest sau pid (`<tên>-<pid>-<tag>.zip`): segment
        // cuối là thẻ, segment trước nữa phải là pid toàn chữ số.
        let partial_zip = name.strip_suffix(".zip").is_some_and(|stem| {
            pid_suffix(stem, '-')
                || match stem.rsplit_once('-') {
                    Some((head, tag)) => {
                        !tag.is_empty()
                            && tag.bytes().all(|b| b.is_ascii_alphanumeric())
                            && pid_suffix(head, '-')
                    }
                    None => false,
                }
        });
        if backup.is_none() && !partial && !partial_zip {
            continue;
        }
        // File vừa tạo có thể đang dùng dở ở tiến trình khác (GUI chạy lúc
        // CLI đang cài): chỉ dọn file cũ, mốc 2 phút là đủ rộng.
        let fresh = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|d| d < max_age));
        if fresh {
            continue;
        }
        let Some(stem) = backup else {
            // `.new`/zip dở của pid khác không thể nối tiếp; giữ lại chỉ tốn
            // tới cả trăm MB trong thư mục portable.
            let _ = std::fs::remove_file(entry.path());
            continue;
        };
        let Some((target_name, _)) = stem.rsplit_once('.') else {
            continue;
        };
        let target = entry.path().with_file_name(target_name);
        if target.exists() {
            let _ = std::fs::remove_file(entry.path());
        } else {
            // Mất bản chính giữa lúc thay file: trả dự phòng về chỗ cũ thay
            // vì xoá — nếu không, app mất luôn bản duy nhất còn chạy được.
            let _ = std::fs::rename(entry.path(), target);
        }
    }
}

/// Ghi đè file đích một cách an toàn (trên Windows file đang chạy sẽ không bị ghi đè).
pub(crate) fn replace_file(new_path: &Path, target: &Path, lang: Lang) -> Result<()> {
    // Dọn dự phòng cũ trước: sót lại không cản được nữa nhờ tên duy nhất,
    // nhưng đĩa portable không phình mãi.
    cleanup_stale_backups();
    if !target.exists() {
        std::fs::rename(new_path, target)
            .with_context(|| lang.cannot_install(target.display()))?;
        return Ok(());
    }

    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "yt-dlp".into());
    // Tên duy nhất theo pid tiến trình này: bản cũ đang chạy còn giữ file
    // `.old` của lần cập nhật trước không làm rename lần này thất bại.
    let backup = target.with_file_name(format!("{file_name}.{}.old", std::process::id()));

    let backed_up = std::fs::rename(target, &backup).is_ok();
    if !backed_up {
        // File đang bị dùng (đang chạy) — thử xoá trực tiếp.
        std::fs::remove_file(target)
            .with_context(|| lang.cannot_overwrite_running(target.display()))?;
    }

    if std::fs::rename(new_path, target).is_err() {
        if backed_up {
            let _ = std::fs::rename(&backup, target);
        }
        bail!("{}", lang.cannot_install_new(target.display()));
    }
    if backed_up {
        // Bản mới đã vào chỗ. Không xoá được bản sao (tiến trình cũ còn giữ
        // file) chỉ là chưa dọn đĩa: `cleanup_stale_backups` thử lại lần cài
        // sau, không được báo cập nhật thất bại.
        let _ = std::fs::remove_file(&backup);
    }
    Ok(())
}

/// Chạy thử file vừa tải/giải nén rồi thay bản đang dùng; chạy thử lỗi thì
/// xoá file tạm và giữ bản cũ. Dùng chung cho yt-dlp/ffmpeg/Deno — ba luồng
/// cài cùng một trình tự này, chỉ khác hàm đọc phiên bản và câu chữ lỗi.
pub(crate) async fn test_and_replace_tool<F, Fut>(
    tmp_target: PathBuf,
    target: &Path,
    lang: Lang,
    unrunnable_context: &'static str,
    version_of: F,
) -> Result<String>
where
    F: FnOnce(PathBuf, Lang) -> Fut,
    Fut: std::future::Future<Output = Result<String>> + Send,
{
    let ver = match version_of(tmp_target.clone(), lang).await {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_target);
            return Err(e).context(unrunnable_context);
        }
    };
    replace_file(&tmp_target, target, lang)?;
    Ok(ver)
}

/// Trả về phiên bản sau khi cập nhật.
pub async fn install_latest(
    channel: UpdateChannel,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    lang: Lang,
) -> Result<String> {
    paths::ensure_dirs()?;
    let release = latest_release(channel, lang).await?;
    let target = managed_path();
    // Theo pid + thẻ digest: xem `download_verify_extract`.
    let tag = digest_tag(&release.digest);
    let suffix = if tag.is_empty() {
        std::process::id().to_string()
    } else {
        format!("{}-{tag}", std::process::id())
    };
    let tmp = paths::tools_dir().join(format!("{}.{suffix}.new", binary_name()));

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
        // Không hạn tổng: chỉ còn hạn đứng sóng 60s/chunk (xem download_file).
        std::time::Duration::ZERO,
        progress,
        lang,
    )
    .await
    .with_context(|| lang.asset_download_failed(&release.asset_name))?;

    if let Err(e) = verify_sha256(&tmp, &release.digest, lang).await {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).context(lang.strings().ytdlp_sha_mismatch_downloaded);
    }

    // Chạy thử từ file tạm trước khi thay bản đang dùng.
    test_and_replace_tool(tmp, &target, lang, lang.strings().ytdlp_downloaded_unrunnable, |p: PathBuf, l: Lang| async move {
        version(&p, l).await
    })
    .await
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
            Lang::Vi,
        )
        .await
        .unwrap();
        assert!(verify_sha256(&path, &"0".repeat(64), Lang::Vi).await.is_err());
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
        let info = asset_with_digest(find_asset(&json, "dung.zip", Lang::Vi).unwrap(), Lang::Vi).unwrap();
        assert_eq!(info.url, "https://x/d");
        assert_eq!(info.size, 42);
        assert_eq!(info.digest, "sha256:b");
        assert!(find_asset(&json, "khong-co.zip", Lang::Vi).is_err());
        let no_digest = serde_json::json!({"name": "x.zip", "browser_download_url": "https://x/x"});
        assert!(asset_with_digest(&no_digest, Lang::Vi).is_err());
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
        replace_file(&new, &target, Lang::Vi).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(!new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_file_replaces_existing_and_removes_backup() {
        let (dir, new, target) = replace_fixture("existing");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&new, b"new2").unwrap();
        replace_file(&new, &target, Lang::Vi).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new2");
        assert!(!new.exists());
        // Không sót file `.old` nào (tên dự phòng theo pid cũng phải bị xoá).
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".old"))
            .collect();
        assert!(leftovers.is_empty(), "còn sót file dự phòng: {leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_stale_backups_restores_backup_when_target_missing() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-cleanup-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("yt-dlp.exe");
        let backup = dir.join("yt-dlp.exe.1234.old");
        std::fs::write(&backup, b"old").unwrap();
        cleanup_stale_backups_in(&dir, std::time::Duration::ZERO);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert!(!backup.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_stale_backups_removes_new_and_zip_partials() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-cleanup-partial-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let new_file = dir.join("yt-dlp.exe.1234.new");
        let zip_file = dir.join("ffmpeg-build-5678.zip");
        let keep_new = dir.join("ffmpeg.exe.9.new");
        std::fs::write(&new_file, b"partial").unwrap();
        std::fs::write(&zip_file, b"partial").unwrap();
        std::fs::write(&keep_new, b"dang-tai").unwrap();

        // File vừa tạo phải được giữ: có thể là bản cài đang chạy ở tiến trình khác.
        cleanup_stale_backups_in(&dir, std::time::Duration::from_secs(120));
        assert!(keep_new.exists());

        cleanup_stale_backups_in(&dir, std::time::Duration::ZERO);
        assert!(!new_file.exists(), "file .new cũ phải bị xoá");
        assert!(!zip_file.exists(), "zip tải dở cũ phải bị xoá");
        assert!(!keep_new.exists(), "hết hạn thì file .new cũng bị xoá");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_api_url_maps_channel_to_repo() {
        assert_eq!(
            release_api_url(UpdateChannel::Stable),
            "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest"
        );
        assert_eq!(
            release_api_url(UpdateChannel::Nightly),
            "https://api.github.com/repos/yt-dlp/yt-dlp-nightly-builds/releases/latest"
        );
        assert_eq!(repo_label(UpdateChannel::Stable), "yt-dlp/yt-dlp");
        assert_eq!(
            repo_label(UpdateChannel::Nightly),
            "yt-dlp/yt-dlp-nightly-builds"
        );
    }

    #[cfg(windows)]
    #[test]
    fn replace_file_fails_when_target_is_locked() {
        use std::os::windows::fs::OpenOptionsExt;
        let (dir, new, target) = replace_fixture("locked");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        // Khoá không chia sẻ như tiến trình đang chạy: không rename/xoá được.
        let locked = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&target)
            .unwrap();
        let result = replace_file(&new, &target, Lang::Vi);
        assert!(result.is_err(), "file bị khoá phải báo lỗi");
        drop(locked);
        assert_eq!(std::fs::read(&target).unwrap(), b"old", "bản cũ giữ nguyên");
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
    fn extract_exe_capped_removes_zip_on_bad_archive() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-extract-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("ffmpeg-build.zip");
        std::fs::write(&zip_path, b"not a zip").unwrap();
        assert!(
            extract_exe_capped(&zip_path, "ffmpeg.exe", MAX_EXTRACTED_EXE_BYTES, Lang::Vi).is_err()
        );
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
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file("ffmpeg.exe", opts).unwrap();
            writer.write_all(b"0123456789").unwrap();
            writer.finish().unwrap();
        }
        assert!(extract_exe_capped(&zip_path, "ffmpeg.exe", 4, Lang::Vi).is_err());
        assert!(!zip_path.exists(), "zip quá cỡ phải bị xoá");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_file_rejects_body_over_cap_without_creating_dest() {
        let url = serve_once(b"0123456789").await;
        let (dir, dest) = download_fixture("over-cap");
        let result = download_file(
            &url,
            &dest,
            4,
            std::time::Duration::from_secs(30),
            None,
            Lang::Vi,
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
            Lang::Vi,
        )
        .await
        .unwrap();
        assert_eq!(written, 3);
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"abc");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_file_total_timeout_keeps_partial_file() {
        let url = serve_once(b"0123456789").await;
        let (dir, dest) = download_fixture("total-timeout");
        let result = download_file(
            &url,
            &dest,
            100,
            std::time::Duration::from_nanos(1),
            None,
            Lang::Vi,
        )
        .await;
        let error = result.expect_err("hết hạn tổng phải lỗi");
        assert!(error.to_string().contains("Quá thời gian"), "{error:#}");
        assert!(dest.exists(), "file dở dang phải được giữ để tải tiếp");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_file_restarts_when_resume_range_start_mismatches() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            // Lần 1: đáp 206 nhưng slice bắt đầu sai điểm client xin.
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                assert!(request.contains("bytes=3-"), "thiếu Range: {request}");
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 2-3/6\r\nConnection: close\r\n\r\ncd",
                    )
                    .await;
            }
            // Lần 2: client phải bỏ phần dở và xin lại từ đầu, không kèm Range.
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                assert!(!request.contains("Range:"), "vẫn gửi Range: {request}");
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabcdef",
                    )
                    .await;
            }
        });
        let url = format!("http://{addr}/file");
        let (dir, dest) = download_fixture("bad-resume-range");
        tokio::fs::write(&dest, b"abc").await.unwrap();

        let written = download_file(&url, &dest, 100, std::time::Duration::ZERO, None, Lang::Vi)
            .await
            .unwrap();
        assert_eq!(written, 6);
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"abcdef");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_file_resumes_partial_with_range_header() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        // Lần 1: đáp thiếu một nửa rồi đóng kết nối. Lần 2: chỉ chấp nhận
        // khi client gửi Range đúng điểm đã tải và đáp 206 phần còn lại.
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc")
                    .await;
                let _ = sock.shutdown().await;
            }
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                assert!(request.contains("bytes=3-"), "thiếu Range: {request}");
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\nContent-Range: bytes 3-5/6\r\nConnection: close\r\n\r\ndef",
                    )
                    .await;
            }
        });
        let url = format!("http://{addr}/file");
        let (dir, dest) = download_fixture("resume");

        let first = download_file(&url, &dest, 100, std::time::Duration::ZERO, None, Lang::Vi).await;
        assert!(first.is_err(), "kết nối đứt giữa chừng phải lỗi");
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"abc");

        let written = download_file(&url, &dest, 100, std::time::Duration::ZERO, None, Lang::Vi)
            .await
            .unwrap();
        assert_eq!(written, 6);
        assert_eq!(tokio::fs::read(&dest).await.unwrap(), b"abcdef");
        let _ = std::fs::remove_dir_all(&dir);
    }
}