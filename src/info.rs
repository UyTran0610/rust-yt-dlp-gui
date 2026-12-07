//! Lấy thông tin media (title, thumbnail, danh sách chất lượng) và playlist từ yt-dlp.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use tokio::process::Command;

use crate::settings::CookieSource;

#[derive(Debug, Clone, Deserialize)]
pub struct RawFormat {
    pub format_id: Option<String>,
    pub height: Option<u64>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub tbr: Option<f64>,
    pub filesize: Option<u64>,
    pub filesize_approx: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawInfo {
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub uploader: Option<String>,
    pub filesize: Option<u64>,
    pub filesize_approx: Option<u64>,
    pub formats: Option<Vec<RawFormat>>,
}

/// Tuỳ chọn khi gọi yt-dlp để lấy thông tin.
#[derive(Clone, Default)]
pub struct FetchOptions {
    /// Cookie lấy từ trình duyệt.
    pub cookie_source: CookieSource,
    /// File `cookies.txt` (dùng thay cho cookie trình duyệt).
    pub cookies_file: Option<String>,
    /// Chỉ giữ định dạng video có codec này (ví dụ "avc" cho H.264).
    pub vcodec_prefix: Option<String>,
    /// Không bung playlist — lấy đúng một video.
    pub single: bool,
}

/// Một lựa chọn chất lượng hiển thị cho người dùng.
#[derive(Debug, Clone)]
pub struct FormatOption {
    pub id: String,
    /// Nhãn hiển thị, ví dụ "1080p60".
    pub label: String,
    pub height: u64,
    pub fps: Option<f64>,
    /// Dung lượng ước tính của video + luồng âm thanh tốt nhất.
    pub size_bytes: Option<u64>,
}

/// Thông tin video đã chuẩn hoá.
#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub title: String,
    pub thumbnail: String,
    pub duration: Option<f64>,
    pub uploader: String,
    pub formats: Vec<FormatOption>,
    /// Dung lượng ước tính của cả video (nếu nguồn có cung cấp).
    pub size_bytes: Option<u64>,
}

/// Kết quả dò một URL: một video đơn hoặc một playlist/kênh/album.
#[derive(Debug, Clone)]
pub enum Probe {
    /// URL trỏ tới đúng một video.
    Video(MediaInfo),
    /// URL trỏ tới playlist, kênh, album hay trang cá nhân.
    Playlist(PlaylistInfo),
}

/// Thông tin playlist đã bung phẳng.
#[derive(Debug, Clone)]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}

/// Một video nằm trong playlist.
#[derive(Debug, Clone)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
}

/// Chuyển thông báo lỗi của yt-dlp sang thông báo dễ hiểu.
pub fn friendly_error(raw: &str) -> String {
    let text = raw.trim();
    let lower = text.to_lowercase();
    if lower.contains("unsupported url") {
        return "URL này không được hỗ trợ".into();
    }
    if lower.contains("video unavailable") {
        return "Video không khả dụng hoặc đã bị ẩn".into();
    }
    if lower.contains("private video") {
        return "Video này ở chế độ riêng tư".into();
    }
    if lower.contains("http error 403") || lower.contains("forbidden") {
        return "Nền tảng từ chối truy cập".into();
    }
    if lower.contains("http error 404") || lower.contains("not found") {
        return "Không tìm thấy video".into();
    }
    if lower.contains("copyright") {
        return "Video bị chặn vì lý do bản quyền".into();
    }
    if lower.contains("geo") || lower.contains("not available in your country") {
        return "Video không khả dụng ở khu vực của bạn".into();
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return "Yêu cầu quá thời gian chờ — hãy thử lại".into();
    }
    if lower.contains("network") || lower.contains("connection") {
        return "Lỗi mạng — hãy kiểm tra kết nối".into();
    }
    if lower.contains("sign in")
        || lower.contains("login required")
        || lower.contains("confirm you are not a bot")
        || lower.contains("confirm you're not a bot")
    {
        return "Cần đăng nhập để xem video này — mở Cài đặt và chọn trình duyệt để dùng cookie"
            .into();
    }
    if lower.contains("cookies database")
        || (lower.contains("could not find") && lower.contains("cookie"))
    {
        return "Không tìm thấy dữ liệu cookie của trình duyệt đã chọn — hãy thử trình duyệt khác trong Cài đặt"
            .into();
    }
    if lower.contains("unable to download") && lower.contains("javascript") {
        return "Cần JavaScript runtime (Deno) cho YouTube — mở Cài đặt và cài Deno".into();
    }

    // Chỉ lấy dòng cuối cùng (yt-dlp hay in nhiều dòng log)
    let last = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(text);
    let last = last.trim();
    if last.chars().count() > 140 {
        let cut: String = last.chars().take(140).collect();
        format!("{cut}…")
    } else {
        last.to_string()
    }
}

/// Thêm tham số lấy cookie. File cookies.txt thắng trình duyệt: gửi cả hai
/// thì yt-dlp trích cookie trình duyệt trước và lỗi của nó là lỗi chí tử,
/// file hợp lệ không cứu được.
fn apply_cookies(cmd: &mut Command, opts: &FetchOptions) {
    if let Some(file) = opts
        .cookies_file
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        cmd.arg("--cookies").arg(file);
    } else if let Some(browser) = opts.cookie_source.browser() {
        cmd.arg("--cookies-from-browser").arg(browser);
    }
}

/// Dò một URL: trả về video đơn hay playlist.
///
/// `opts.single = true` bảo yt-dlp không bung playlist, kể cả URL dạng
/// `watch?v=…&list=…`.
pub async fn probe(ytdlp: &Path, url: &str, opts: &FetchOptions) -> Result<Probe> {
    let mut cmd = Command::new(ytdlp);
    // `--flat-playlist` chỉ liệt kê video của playlist mà không trích xuất chi tiết.
    // Với một video đơn, yt-dlp vẫn trả về đầy đủ danh sách định dạng.
    cmd.arg("--flat-playlist")
        .arg("-J")
        .arg("--no-warnings")
        .arg("--ignore-config");
    if opts.single {
        cmd.arg("--no-playlist");
    }
    // Ép UTF-8: mặc định Python ghi ra theo code page Windows, JSON sẽ có
    // byte không hợp lệ và tiêu đề bị méo.
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.env("PYTHONUTF8", "1");
    apply_cookies(&mut cmd, opts);
    cmd.arg(url);
    // yt-dlp.exe là chương trình console: không cấm thì nó mở cửa sổ console
    // đè lên cửa sổ app.
    crate::proc::hide_console_async(&mut cmd);
    cmd.kill_on_drop(true);
    let out = tokio::time::timeout(std::time::Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp không phản hồi trong 120 giây"))?
        .with_context(|| format!("Không chạy được {}", ytdlp.display()))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", friendly_error(&err));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let json = parse_json_object(&stdout)?;

    // Có "entries" → URL trỏ tới playlist/kênh/album.
    if let Some(entries) = json.get("entries").and_then(|v| v.as_array()) {
        let title = json
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let items = entries.iter().filter_map(parse_entry).collect();
        return Ok(Probe::Playlist(PlaylistInfo {
            title,
            entries: items,
        }));
    }

    let raw: RawInfo =
        serde_json::from_value(json).context("Không đọc được dữ liệu JSON từ yt-dlp")?;
    Ok(Probe::Video(build_media_info(raw, opts)))
}

/// Lấy thông tin một video (không tải playlist).
pub async fn fetch(ytdlp: &Path, url: &str, opts: &FetchOptions) -> Result<MediaInfo> {
    match probe(ytdlp, url, opts).await? {
        Probe::Video(mi) => Ok(mi),
        Probe::Playlist(info) => {
            // URL là playlist nhưng người dùng chỉ muốn một video.
            let first = info
                .entries
                .first()
                .map(|e| e.url.clone())
                .unwrap_or_else(|| url.to_string());
            let mut single = opts.clone();
            single.single = true;
            match probe(ytdlp, &first, &single).await? {
                Probe::Video(mi) => Ok(mi),
                Probe::Playlist(_) => bail!("URL này là playlist, không tải được video đơn"),
            }
        }
    }
}

/// Bóc tách một mục trong danh sách phẳng của playlist.
fn parse_entry(entry: &serde_json::Value) -> Option<PlaylistEntry> {
    let url = entry
        .get("url")
        .and_then(|v| v.as_str())
        .or_else(|| entry.get("webpage_url").and_then(|v| v.as_str()))?;
    let title = entry
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    Some(PlaylistEntry {
        url: url.to_string(),
        title,
    })
}

/// Đọc đối tượng JSON đầu tiên trong output của yt-dlp.
fn parse_json_object(text: &str) -> Result<serde_json::Value> {
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('{') {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(t) {
                return Ok(value);
            }
        }
    }
    // Dự phòng: toàn bộ nội dung là một đối tượng JSON nhiều dòng.
    serde_json::from_str::<serde_json::Value>(text.trim())
        .context("Không đọc được dữ liệu JSON từ yt-dlp")
}

/// Chuyển dữ liệu thô thành thông tin chuẩn hoá.
fn build_media_info(raw: RawInfo, opts: &FetchOptions) -> MediaInfo {
    MediaInfo {
        title: raw.title.unwrap_or_default(),
        thumbnail: normalize_thumbnail(raw.thumbnail.unwrap_or_default()),
        duration: raw.duration,
        uploader: raw.uploader.unwrap_or_default(),
        formats: build_formats(
            raw.formats.unwrap_or_default(),
            opts.vcodec_prefix.as_deref(),
        ),
        size_bytes: raw.filesize.or(raw.filesize_approx),
    }
}

/// YouTube trả về thumbnail dạng .webp; đổi sang .jpg cho phổ biến rộng hơn.
fn normalize_thumbnail(url: String) -> String {
    if url.contains("i.ytimg.com/vi_webp/") {
        return url
            .replace("/vi_webp/", "/vi/")
            .replace(".webp", ".jpg");
    }
    url
}

/// Một ứng viên chất lượng video đã chuẩn hoá.
#[derive(Clone)]
struct VideoCandidate {
    id: String,
    height: u64,
    fps: Option<f64>,
    tbr: f64,
    size: Option<u64>,
    /// Codec video (ví dụ "avc1.640028", "av01.0.08M.08").
    vcodec: String,
    /// Format này đã có sẵn luồng âm thanh (video + âm thanh chung một file).
    has_audio: bool,
}

/// Giữ lại format tốt nhất cho mỗi độ phân giải, sắp xếp giảm dần.
///
/// Dung lượng ước tính = dung lượng video + dung lượng luồng âm thanh tốt nhất
/// (vì video tải về luôn đi kèm một luồng âm thanh riêng).
///
/// `vcodec_prefix` lọc theo codec (ví dụ "avc" để chỉ giữ H.264); nếu không
/// có định dạng nào khớp thì giữ nguyên danh sách để không bị trống.
fn build_formats(raw: Vec<RawFormat>, vcodec_prefix: Option<&str>) -> Vec<FormatOption> {
    // 1. Luồng âm thanh tốt nhất — dùng để cộng thêm dung lượng cho video.
    let audio_size = raw
        .iter()
        .filter(|f| {
            f.height.is_none()
                && f.vcodec.as_deref() == Some("none")
                && f.acodec
                    .as_deref()
                    .map(|c| c != "none")
                    .unwrap_or(false)
        })
        .filter_map(|f| f.filesize.or(f.filesize_approx))
        .max();

    // 2. Ứng viên video: bỏ qua luồng chỉ có âm thanh.
    let mut candidates: Vec<VideoCandidate> = Vec::new();
    for f in raw {
        let Some(height) = f.height else { continue };
        if f.vcodec.as_deref() == Some("none") {
            continue;
        }
        let Some(id) = f.format_id.clone() else {
            continue;
        };
        candidates.push(VideoCandidate {
            id,
            height,
            fps: f.fps,
            tbr: f.tbr.unwrap_or(0.0),
            size: f.filesize.or(f.filesize_approx),
            vcodec: f.vcodec.clone().unwrap_or_default(),
            has_audio: f
                .acodec
                .as_deref()
                .map(|c| c != "none")
                .unwrap_or(false),
        });
    }

    // 2b. Lọc codec nếu người dùng yêu cầu (ví dụ chỉ H.264).
    if let Some(prefix) = vcodec_prefix {
        let filtered: Vec<VideoCandidate> = candidates
            .iter()
            .filter(|c| c.vcodec.starts_with(prefix))
            .cloned()
            .collect();
        if !filtered.is_empty() {
            candidates = filtered;
        }
    }

    // 3. Mỗi độ phân giải chỉ giữ một mức tốt nhất.
    let mut by_height: HashMap<u64, VideoCandidate> = HashMap::new();
    for c in candidates {
        match by_height.get_mut(&c.height) {
            Some(current) => {
                if c.tbr > current.tbr {
                    *current = c;
                }
            }
            None => {
                by_height.insert(c.height, c);
            }
        }
    }

    let mut out: Vec<FormatOption> = by_height
        .into_values()
        .map(|c| {
            // Format đã có sẵn âm thanh thì không cộng thêm luồng âm thanh riêng.
            let size = c.size.map(|s| {
                if c.has_audio {
                    s
                } else {
                    s.saturating_add(audio_size.unwrap_or(0))
                }
            });
            FormatOption {
                label: format_label(c.height, c.fps),
                id: c.id,
                height: c.height,
                fps: c.fps,
                size_bytes: size,
            }
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.height));
    out
}

/// Nhãn chất lượng: "1080p", thêm hậu tố fps cho video từ 50fps trở lên.
fn format_label(height: u64, fps: Option<f64>) -> String {
    let mut label = format!("{height}p");
    if let Some(fps) = fps {
        let rounded = fps.round();
        if rounded >= 50.0 {
            label.push_str(&(rounded as u64).to_string());
        }
    }
    label
}

/// Định dạng thời lượng (giây) thành mm:ss.
pub fn format_duration(seconds: Option<f64>) -> String {
    let Some(total) = seconds else {
        return String::new();
    };
    let total = total.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_label_adds_fps_suffix_from_50fps() {
        assert_eq!(format_label(1080, None), "1080p");
        assert_eq!(format_label(1080, Some(60.0)), "1080p60");
        assert_eq!(format_label(1080, Some(59.94)), "1080p60");
        assert_eq!(format_label(720, Some(30.0)), "720p");
    }

    #[test]
    fn build_formats_keeps_best_tbr_per_height_and_sums_audio_size() {
        let raw = vec![
            RawFormat {
                format_id: Some("137".into()),
                height: Some(1080),
                fps: Some(60.0),
                vcodec: Some("avc1".into()),
                acodec: Some("none".into()),
                tbr: Some(4000.0),
                filesize: Some(40_000_000),
                filesize_approx: None,
            },
            RawFormat {
                format_id: Some("136".into()),
                height: Some(1080),
                fps: Some(30.0),
                vcodec: Some("avc1".into()),
                acodec: Some("none".into()),
                tbr: Some(2000.0),
                filesize: Some(20_000_000),
                filesize_approx: None,
            },
            RawFormat {
                format_id: Some("251".into()),
                height: None,
                fps: None,
                vcodec: Some("none".into()),
                acodec: Some("opus".into()),
                tbr: None,
                filesize: Some(5_000_000),
                filesize_approx: None,
            },
        ];

        let formats = build_formats(raw, None);
        assert_eq!(formats.len(), 1);
        let f = &formats[0];
        // Giữ mức tbr cao nhất (137) và cộng thêm luồng âm thanh tốt nhất.
        assert_eq!(f.id, "137");
        assert_eq!(f.label, "1080p60");
        assert_eq!(f.size_bytes, Some(45_000_000));
    }

    #[test]
    fn build_formats_without_size_keeps_none() {
        let raw = vec![RawFormat {
            format_id: Some("22".into()),
            height: Some(720),
            fps: None,
            vcodec: Some("avc1".into()),
            acodec: Some("none".into()),
            tbr: Some(1000.0),
            filesize: None,
            filesize_approx: None,
        }];
        let formats = build_formats(raw, None);
        assert_eq!(formats[0].size_bytes, None);
        assert_eq!(formats[0].label, "720p");
    }

    #[test]
    fn friendly_error_points_to_settings_for_login_errors() {
        let msg = friendly_error("ERROR: Sign in to confirm you're not a bot");
        assert!(msg.contains("Cài đặt"));
    }

    #[test]
    fn friendly_error_explains_missing_browser_cookie_database() {
        let msg = friendly_error(
            "ERROR: could not find firefox cookies database in \
             'C:\\Users\\Uy\\AppData\\Roaming\\Mozilla\\Firefox\\Profiles'",
        );
        assert!(msg.contains("cookie"), "{msg}");
        assert!(msg.contains("Cài đặt"), "{msg}");
        assert!(!msg.contains("ERROR"), "{msg}");
    }

    #[test]
    fn json_object_is_found_even_with_log_lines_before_it() {
        let text = "[youtube] Extracting URL\n{\"_type\": \"video\", \"title\": \"x\"}\n";
        let value = parse_json_object(text).expect("phải đọc được JSON");
        assert_eq!(value.get("title").and_then(|v| v.as_str()), Some("x"));
    }

    #[test]
    fn playlist_entries_are_parsed_from_flat_json() {
        let json = serde_json::json!({
            "_type": "playlist",
            "title": "Kênh của tôi",
            "entries": [
                {"_type": "url", "url": "https://www.youtube.com/watch?v=a", "title": "A"},
                null,
                {"_type": "url", "url": "https://www.youtube.com/watch?v=b", "title": "B"}
            ]
        });
        let entries = json["entries"].as_array().unwrap();
        let items: Vec<PlaylistEntry> = entries.iter().filter_map(parse_entry).collect();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].url, "https://www.youtube.com/watch?v=a");
        assert_eq!(items[1].title, "B");
    }
}
