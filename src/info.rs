//! Lấy thông tin media (title, thumbnail, danh sách chất lượng) và playlist từ yt-dlp.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::i18n::Lang;
use crate::settings::{CookieSource, JsRuntimeChoice};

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
    /// Đuôi container gốc của luồng (webm/mp4…), để nhãn phân biệt bản cùng độ phân giải.
    pub ext: Option<String>,
    /// "HDR10"/"Dolby Vision"… khi JSON có; thiếu hoặc "SDR" là bản thường.
    pub dynamic_range: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawInfo {
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub uploader: Option<String>,
    pub formats: Option<Vec<RawFormat>>,
}

#[derive(Clone, Default)]
pub struct FetchOptions {
    pub cookie_source: CookieSource,
    /// File `cookies.txt` (dùng thay cho cookie trình duyệt).
    pub cookies_file: Option<String>,
    /// Chỉ giữ định dạng video có codec này (ví dụ "avc" cho H.264).
    pub vcodec_prefix: Option<String>,
    /// Không bung playlist — lấy đúng một video.
    pub single: bool,
    /// Proxy giống hệt lúc tải (`--proxy`): thiếu thì dò đi thẳng, lúc tải
    /// lại qua proxy — dễ timeout hoặc thiếu định dạng.
    pub proxy: Option<String>,
    /// JS runtime giống hệt lúc tải: bản Deno app cài nằm trong `tools\`,
    /// không có trên PATH nên probe phải truyền đường dẫn này.
    pub js_runtime_choice: JsRuntimeChoice,
    /// Phiên bản yt-dlp đang dùng — quyết định có truyền cờ `--js-runtimes`.
    pub ytdlp_version: Option<String>,
    /// Trần số mục playlist lấy khi dò (`--playlist-items`). Bỏ qua trần ở
    /// yt-dlp thì app vẫn phải tải+parse toàn bộ JSON phẳng rồi mới cắt.
    pub playlist_limit: Option<usize>,
    /// Tham số yt-dlp bổ sung (đã lọc cờ xung đột), giống hệt lúc tải.
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FormatOption {
    pub id: String,
    /// Nhãn hiển thị, ví dụ "1080p60".
    pub label: String,
    pub height: u64,
    pub fps: Option<f64>,
    /// Dung lượng ước tính của video + luồng âm thanh tốt nhất.
    pub size_bytes: Option<u64>,
    /// Suy từ `tbr` (thường là bitrate đỉnh của HLS) nên file thật hay nhỏ hơn.
    pub size_is_upper_bound: bool,
    /// Họ codec ("AVC", "VP9"…), rỗng khi JSON không có.
    pub codec: String,
    pub hdr: bool,
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub title: String,
    pub thumbnail: String,
    pub duration: Option<f64>,
    pub uploader: String,
    pub formats: Vec<FormatOption>,
}

/// Kết quả dò một URL: một video đơn hoặc một playlist/kênh/album.
#[derive(Debug, Clone)]
pub enum Probe {
    Video(MediaInfo),
    Playlist(PlaylistInfo),
}

#[derive(Debug, Clone)]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
    /// Số mục bị cắt ở nguồn (`--playlist-items`): `playlist_count` trừ số
    /// mục thật sự trả về. 0 khi nguồn không báo tổng. Để nơi gọi báo đúng
    /// số mục bị bỏ qua thay vì chỉ đếm phần ngân sách của app cắt.
    pub dropped: usize,
}

#[derive(Debug, Clone)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
}

/// Chuyển thông báo lỗi của yt-dlp sang thông báo dễ hiểu.
pub fn friendly_error(raw: &str, lang: Lang) -> String {
    let text = raw.trim();
    let lower = text.to_lowercase();
    // Mỗi nhánh trả một chuỗi đã dịch sẵn cho lang đang dùng.
    let t = |vi: &'static str, en: &'static str| -> String {
        match lang {
            Lang::Vi => vi.to_string(),
            Lang::En => en.to_string(),
        }
    };
    if lower.contains("unsupported url") {
        return t("Link này không được hỗ trợ", "This link is not supported");
    }
    if lower.contains("video unavailable") {
        return t("Video không khả dụng hoặc đã bị ẩn", "This video is unavailable or hidden");
    }
    if lower.contains("private video") {
        return t("Video này ở chế độ riêng tư", "This video is private");
    }
    if lower.contains("http error 403") || lower.contains("forbidden") {
        return t("Nền tảng từ chối truy cập", "The platform refused access");
    }
    if lower.contains("http error 404")
        || lower.contains("404 not found")
        || lower.contains("video not found")
    {
        return t("Không tìm thấy video", "Video not found");
    }
    if lower.contains("copyright") {
        return t("Video bị chặn vì lý do bản quyền", "This video is blocked for copyright reasons");
    }
    if lower.contains("geo restrict")
        || lower.contains("geo-restrict")
        || lower.contains("not available in your country")
    {
        return t("Video không khả dụng ở khu vực của bạn", "This video is not available in your region");
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return t("Yêu cầu quá thời gian chờ. Hãy thử lại", "The request timed out. Try again");
    }
    if lower.contains("network") || lower.contains("connection") {
        return t("Lỗi mạng. Hãy kiểm tra kết nối", "Network error. Check your connection");
    }
    if lower.contains("sign in")
        || lower.contains("login required")
        || lower.contains("confirm you are not a bot")
        || lower.contains("confirm you're not a bot")
    {
        return t(
            "Cần đăng nhập để xem video này. Mở Cài đặt và chọn trình duyệt để dùng cookie",
            "Sign-in is required for this video. Open Settings and pick a browser for cookies",
        );
    }
    if lower.contains("cookies database")
        || (lower.contains("could not find") && lower.contains("cookie"))
    {
        return t(
            "Không tìm thấy dữ liệu cookie của trình duyệt đã chọn. Hãy thử trình duyệt khác trong Cài đặt",
            "No cookie data found for the selected browser. Try another browser in Settings",
        );
    }
    if lower.contains("unable to download") && lower.contains("javascript") {
        return t(
            "Cần JavaScript runtime (Deno) cho YouTube. Mở Cài đặt và cài Deno",
            "A JavaScript runtime (Deno) is required for YouTube. Open Settings and install Deno",
        );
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

/// Thiết lập dùng chung cho mọi lệnh yt-dlp (probe lẫn tải): bỏ config của
/// người dùng, ép UTF-8 (mặc định Python ghi theo code page Windows, JSON và
/// tiêu đề có dấu sẽ hỏng) và ẩn cửa sổ console.
pub(crate) fn apply_base(cmd: &mut Command) {
    cmd.arg("--ignore-config");
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.env("PYTHONUTF8", "1");
    crate::proc::hide_console_async(cmd);
}

/// Giá trị `--playlist-items` khi dò playlist có trần; video đơn (single) và
/// trần 0 thì không truyền.
fn playlist_items_arg(opts: &FetchOptions) -> Option<String> {
    if opts.single {
        return None;
    }
    opts.playlist_limit
        .filter(|n| *n > 0)
        .map(|n| format!("1-{n}"))
}

/// Trần stdout của probe. JSON thật (một video, hoặc playlist 500 mục) nhỏ
/// hơn rất nhiều; vượt ngưỡng là extractor hỏng, không được giữ cả trong RAM.
const MAX_PROBE_STDOUT: usize = 32 * 1024 * 1024;

/// Đọc stdout tới hạn `max`: vượt hạn thì bỏ, tránh giữ cả JSON khổng lồ.
/// `cap_hit` báo cho vòng chờ ở `probe` giết tiến trình ngay: chỉ bail ở đây
/// mà không giết thì `join!` vẫn chờ child thoát/hết 120 giây.
async fn read_capped<R: tokio::io::AsyncRead + Unpin>(
    mut pipe: R,
    max: usize,
    lang: Lang,
    cap_hit: &AtomicBool,
) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = pipe.read(&mut chunk).await?;
        if n == 0 {
            return Ok(buf);
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > max {
            cap_hit.store(true, Ordering::Relaxed);
            bail!("{}", lang.probe_data_too_big(max / (1024 * 1024)));
        }
    }
}

/// `opts.single = true` bảo yt-dlp không bung playlist, kể cả URL dạng
/// `watch?v=…&list=…`.
pub async fn probe(ytdlp: &Path, url: &str, opts: &FetchOptions, lang: Lang) -> Result<Probe> {
    // Ô riêng cho probe (xem download.rs): không tranh ô với lượt tải.
    // Hạn chờ nằm ngay ở bước xếp hàng, không phải chỉ lúc chạy — nếu không
    // thẻ treo "Đang lấy thông tin…" nhiều giờ khi hàng đợi không nhúc nhích.
    let _permit = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        crate::download::probe_slots().clone().acquire_owned(),
    )
    .await
    .map_err(|_| anyhow::anyhow!("{}", lang.strings().probe_queue_timeout))?
    .map_err(|_| anyhow::anyhow!("{}", lang.strings().probe_slot_failed))?;
    let mut cmd = Command::new(ytdlp);
    apply_base(&mut cmd);
    // `--flat-playlist` chỉ liệt kê video của playlist mà không trích xuất chi tiết.
    // Với một video đơn, yt-dlp vẫn trả về đầy đủ danh sách định dạng.
    cmd.arg("--flat-playlist").arg("-J").arg("--no-warnings");
    if opts.single {
        cmd.arg("--no-playlist");
    } else if let Some(items) = playlist_items_arg(opts) {
        cmd.arg("--playlist-items").arg(items);
    }
    // Cookie, proxy, JS runtime: dùng chung với lúc tải
    // (`download::shared_ytdlp_args`) — thiếu proxy/runtime thì dò đi thẳng
    // trong khi tải lại qua proxy, và chất lượng thấy được thấp hơn thật.
    cmd.args(crate::download::shared_ytdlp_args(
        &opts.cookie_source,
        &opts.cookies_file,
        &opts.proxy,
        opts.js_runtime_choice,
        opts.ytdlp_version.as_deref(),
        &opts.extra_args,
    ));
    // `--` trước URL: URL (kể cả từ playlist do trang cấp) không bao giờ bị
    // đọc thành một tuỳ chọn của yt-dlp.
    cmd.arg("--").arg(url);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let mut child = cmd
        .spawn()
        .with_context(|| lang.cannot_run(ytdlp.display()))?;
    let pid = child.id();
    // Drop guard: huỷ future (xoá danh sách giữa đợt dò) cũng giết cả cây,
    // không chỉ tiến trình cha PyInstaller. Không kill_on_drop: sẽ giết cha
    // trước khi taskkill của guard kịp tìm thấy PID.
    let mut guard = crate::proc::KillTreeOnDrop::new(pid);
    // Đọc tay thay vì `wait_with_output`: stdout chỉ giữ tới `MAX_PROBE_STDOUT`,
    // còn stderr chỉ để dựng thông báo lỗi nên chỉ giữ đoạn cuối ~256 KB như
    // đường tải — extractor hỏng có thể phun cảnh báo không giới hạn trong
    // 120 giây chờ, không được để RAM phình theo.
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let cap_hit = Arc::new(AtomicBool::new(false));
    let cap_hit_stdout = Arc::clone(&cap_hit);
    let read_stdout = async move {
        match stdout_pipe.as_mut() {
            Some(pipe) => read_capped(pipe, MAX_PROBE_STDOUT, lang, &cap_hit_stdout).await,
            None => Ok(Vec::new()),
        }
    };
    let read_stderr = async move {
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        if let Some(pipe) = stderr_pipe.as_mut() {
            loop {
                match pipe.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.len() > 256_000 {
                            let cut = buf.len() - 32_000;
                            buf.drain(..cut);
                        }
                    }
                }
            }
        }
        buf
    };
    let joined_fut = async { tokio::join!(read_stdout, read_stderr, child.wait()) };
    tokio::pin!(joined_fut);
    // Hạn 120 giây giữ nguyên qua các nhịp poll 50ms ở dưới (sleep tạo lại mỗi
    // vòng lặp sẽ tự lùi hạn mãi).
    let deadline = tokio::time::sleep(std::time::Duration::from_secs(120));
    tokio::pin!(deadline);
    let mut cap_killed = false;
    let out = loop {
        tokio::select! {
            joined = &mut joined_fut => {
                let (stdout_res, stderr, status_res) = joined;
                let stdout = stdout_res?;
                let status = status_res
                    .with_context(|| lang.cannot_run(ytdlp.display()))?;
                break std::process::Output { status, stdout, stderr };
            }
            _ = &mut deadline => {
                if let Some(pid) = pid {
                    crate::proc::kill_tree_async(pid).await;
                }
                guard.disarm();
                bail!("{}", lang.strings().ytdlp_no_response_120);
            }
            // Trần stdout đã chạm: giết cây ngay thay vì chờ child tự thoát
            // tới hết hạn. Lỗi trần vẫn về qua `stdout_res` ở nhánh trên.
            _ = tokio::time::sleep(std::time::Duration::from_millis(50)) => {
                if cap_hit.load(Ordering::Relaxed) && !cap_killed {
                    cap_killed = true;
                    if let Some(pid) = pid {
                        crate::proc::kill_tree_async(pid).await;
                    }
                    guard.disarm();
                }
            }
        }
    };
    guard.disarm();

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", friendly_error(&err, lang));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let json = parse_json_object(&stdout, lang)?;

    // Có "entries" → URL trỏ tới playlist/kênh/album.
    if let Some(entries) = json.get("entries").and_then(|v| v.as_array()) {
        let title = json
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let items: Vec<PlaylistEntry> = entries.iter().filter_map(parse_entry).collect();
        let dropped = playlist_source_dropped(&json, items.len());
        return Ok(Probe::Playlist(PlaylistInfo {
            title,
            entries: items,
            dropped,
        }));
    }

    let raw: RawInfo =
        serde_json::from_value(json).context(lang.strings().ytdlp_bad_json)?;
    Ok(Probe::Video(build_media_info(raw, opts)))
}

pub async fn fetch(ytdlp: &Path, url: &str, opts: &FetchOptions, lang: Lang) -> Result<MediaInfo> {
    match probe(ytdlp, url, opts, lang).await? {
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
            match probe(ytdlp, &first, &single, lang).await? {
                Probe::Video(mi) => Ok(mi),
                Probe::Playlist(_) => bail!("{}", lang.strings().playlist_single_failed),
            }
        }
    }
}

/// Số mục playlist bị cắt ở nguồn: tổng `playlist_count` trừ số mục yt-dlp
/// trả về sau `--playlist-items`. Thiếu tổng thì 0 (không đoán số bị bỏ qua).
fn playlist_source_dropped(json: &serde_json::Value, returned: usize) -> usize {
    json.get("playlist_count")
        .and_then(|v| v.as_u64())
        .map(|total| total.saturating_sub(returned as u64) as usize)
        .unwrap_or(0)
}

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
fn parse_json_object(text: &str, lang: Lang) -> Result<serde_json::Value> {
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
        .context(lang.strings().ytdlp_bad_json)
}

fn build_media_info(raw: RawInfo, opts: &FetchOptions) -> MediaInfo {
    MediaInfo {
        title: raw.title.unwrap_or_default(),
        thumbnail: normalize_thumbnail(raw.thumbnail.unwrap_or_default()),
        duration: raw.duration,
        uploader: raw.uploader.unwrap_or_default(),
        formats: build_formats(
            raw.formats.unwrap_or_default(),
            raw.duration,
            opts.vcodec_prefix.as_deref(),
        ),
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

#[derive(Clone)]
struct VideoCandidate {
    id: String,
    height: u64,
    fps: Option<f64>,
    tbr: f64,
    size: Option<(u64, bool)>,
    exact_size: bool,
    /// Codec video (ví dụ "avc1.640028", "av01.0.08M.08").
    vcodec: String,
    /// Format này đã có sẵn luồng âm thanh (video + âm thanh chung một file).
    has_audio: bool,
    ext: Option<String>,
    dynamic_range: Option<String>,
}

/// (số byte, có phải suy từ `tbr` không). yt-dlp không tự điền `filesize_approx`
/// cho định dạng manifest (m3u8/DASH) nên phải tự tính; `tbr` tính bằng kbit/s.
fn estimate_size(f: &RawFormat, duration: Option<f64>) -> Option<(u64, bool)> {
    if let Some(size) = f.filesize.or(f.filesize_approx) {
        return Some((size, false));
    }
    let (tbr, secs) = (f.tbr?, duration?);
    (tbr > 0.0 && secs > 0.0).then_some(((tbr * 125.0 * secs) as u64, true))
}

/// Thứ tự codec trong menu như cũ: tới 1080p lấy AVC vì máy nào cũng phát
/// được; cao hơn thì YouTube không có AVC, lấy VP9 rồi mới tới AV1.
fn menu_codec_rank(height: u64, codec: &str) -> u8 {
    let order: [&str; 3] = if height > 1080 {
        ["VP9", "AV1", "HEVC"]
    } else {
        ["AVC", "VP9", "AV1"]
    };
    order.iter().position(|c| *c == codec).unwrap_or(order.len()) as u8
}

/// Thứ tự codec cho lựa chọn mặc định: VP9 trước, rồi AVC, còn lại xếp sau.
fn default_codec_rank(codec: &str) -> u8 {
    let order = ["VP9", "AVC", "AV1", "HEVC"];
    order.iter().position(|c| *c == codec).unwrap_or(order.len()) as u8
}

/// Lựa chọn mặc định của dropdown: độ phân giải cao nhất, cùng bậc thì
/// VP9 → AVC → codec còn lại. Thứ tự menu vẫn theo `build_formats` như cũ,
/// nên bản mặc định không nhất thiết đứng đầu danh sách.
pub fn default_format(formats: &[FormatOption]) -> Option<&FormatOption> {
    formats.iter().min_by_key(|f| {
        (
            std::cmp::Reverse((f.height, is_high_fps(f.fps))),
            f.hdr,
            default_codec_rank(&f.codec),
            std::cmp::Reverse(f.size_bytes.unwrap_or(0)),
        )
    })
}

fn is_high_fps(fps: Option<f64>) -> bool {
    // Làm tròn như nhãn hiển thị: 49.6 hiện "50" thì phải xếp nhóm fps cao.
    fps.is_some_and(|f| f.round() >= 50.0)
}

/// Giữ lại format tốt nhất cho mỗi độ phân giải, sắp xếp giảm dần.
///
/// Dung lượng ước tính = dung lượng video + dung lượng luồng âm thanh tốt nhất
/// (vì video tải về luôn đi kèm một luồng âm thanh riêng).
///
/// `vcodec_prefix` lọc theo codec (ví dụ "avc" để chỉ giữ H.264); nếu không
/// có định dạng nào khớp thì giữ nguyên danh sách để không bị trống.
fn build_formats(
    raw: Vec<RawFormat>,
    duration: Option<f64>,
    vcodec_prefix: Option<&str>,
) -> Vec<FormatOption> {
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
        .filter_map(|f| estimate_size(f, duration))
        .max();

    let mut candidates: Vec<VideoCandidate> = Vec::new();
    for f in raw {
        let Some(height) = f.height else { continue };
        if f.vcodec.as_deref() == Some("none") {
            continue;
        }
        let Some(id) = f.format_id.clone() else {
            continue;
        };
        let size = estimate_size(&f, duration);
        candidates.push(VideoCandidate {
            id,
            height,
            fps: f.fps,
            tbr: f.tbr.unwrap_or(0.0),
            size,
            exact_size: f.filesize.is_some(),
            vcodec: f.vcodec.clone().unwrap_or_default(),
            has_audio: f
                .acodec
                .as_deref()
                .map(|c| c != "none")
                .unwrap_or(false),
            ext: f.ext.clone(),
            dynamic_range: f.dynamic_range.clone(),
        });
    }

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

    // Gom theo độ phân giải + mốc fps + họ codec + HDR: bản 60fps bitrate thấp
    // và VP9/AV1 cùng độ phân giải không bị nuốt bởi bản thắng tbr.
    let mut by_height: HashMap<(u64, bool, String, bool), VideoCandidate> = HashMap::new();
    for c in candidates {
        let key = (
            c.height,
            is_high_fps(c.fps),
            codec_family(&c.vcodec),
            is_hdr(c.dynamic_range.as_deref()),
        );
        match by_height.get_mut(&key) {
            Some(current) => {
                // Bản có `filesize` thật (tải trực tiếp) thắng bản HLS cùng
                // bậc: `tbr` của HLS bị đội lên nên so bitrate không công bằng.
                if (c.exact_size, c.tbr) > (current.exact_size, current.tbr) {
                    *current = c;
                }
            }
            None => {
                by_height.insert(key, c);
            }
        }
    }

    // Thứ tự này là thứ tự trong menu khi mở dropdown, giữ như cũ; lựa chọn
    // mặc định chọn riêng theo `default_format`. So fps theo mốc để 29.97 và
    // 30 không phá thứ tự.
    let mut winners: Vec<VideoCandidate> = by_height.into_values().collect();
    winners.sort_by(|a, b| {
        let key = |c: &VideoCandidate| {
            (
                std::cmp::Reverse((c.height, is_high_fps(c.fps))),
                is_hdr(c.dynamic_range.as_deref()),
                menu_codec_rank(c.height, &codec_family(&c.vcodec)),
            )
        };
        key(a).cmp(&key(b)).then_with(|| b.tbr.total_cmp(&a.tbr))
    });
    winners
        .into_iter()
        .map(|c| {
            let audio = audio_size.filter(|_| !c.has_audio);
            let size = c
                .size
                .map(|(s, _)| s.saturating_add(audio.map_or(0, |a| a.0)));
            let upper_bound = c.size.is_some_and(|s| s.1) || audio.is_some_and(|a| a.1);
            let codec = codec_family(&c.vcodec);
            FormatOption {
                label: format_label(
                    c.height,
                    c.fps,
                    &codec,
                    c.ext.as_deref(),
                    c.dynamic_range.as_deref(),
                ),
                id: c.id,
                height: c.height,
                fps: c.fps,
                size_bytes: size,
                size_is_upper_bound: size.is_some() && upper_bound,
                codec,
                hdr: is_hdr(c.dynamic_range.as_deref()),
            }
        })
        .collect()
}

/// Họ codec rút từ `vcodec` ("avc1.640028" → "AVC", "vp09..." → "VP9").
fn codec_family(vcodec: &str) -> String {
    let head = vcodec
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match head.as_str() {
        "" | "none" => String::new(),
        _ if head.starts_with("avc") => "AVC".into(),
        _ if head.starts_with("vp9") || head.starts_with("vp09") => "VP9".into(),
        _ if head.starts_with("av01") || head.starts_with("av1") => "AV1".into(),
        _ if head.starts_with("hev") || head.starts_with("hvc") => "HEVC".into(),
        _ => head.to_ascii_uppercase(),
    }
}

fn is_hdr(dynamic_range: Option<&str>) -> bool {
    match dynamic_range.map(|d| d.trim().to_ascii_uppercase()) {
        Some(d) => !d.is_empty() && d != "SDR" && d != "NONE",
        None => false,
    }
}

/// Nhãn chất lượng: "1080p60 · VP9 · HDR10 · webm" — thêm hậu tố fps cho
/// video từ 50fps trở lên, phần nào JSON không có thì bỏ.
fn format_label(
    height: u64,
    fps: Option<f64>,
    codec: &str,
    ext: Option<&str>,
    dynamic_range: Option<&str>,
) -> String {
    let mut label = format!("{height}p");
    if let Some(fps) = fps {
        let rounded = fps.round();
        if rounded >= 50.0 {
            label.push_str(&(rounded as u64).to_string());
        }
    }
    if !codec.is_empty() {
        label.push_str(" · ");
        label.push_str(codec);
    }
    if is_hdr(dynamic_range) {
        label.push_str(" · ");
        label.push_str(dynamic_range.unwrap_or_default().trim());
    }
    if let Some(ext) = ext.map(str::trim).filter(|e| !e.is_empty()) {
        label.push_str(" · ");
        label.push_str(&ext.to_ascii_lowercase());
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
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn probe_stdout_under_cap_is_returned() {
        let (mut writer, reader) = tokio::io::duplex(8);
        writer.write_all(b"{}").await.unwrap();
        drop(writer);
        let cap_hit = AtomicBool::new(false);
        assert_eq!(
            read_capped(reader, 32, Lang::Vi, &cap_hit).await.unwrap(),
            b"{}"
        );
        assert!(!cap_hit.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn probe_stdout_over_cap_is_rejected() {
        // Extractor hỏng phun JSON khổng lồ: phải dừng đọc, không giữ hết RAM.
        // Cờ chạm trần phải bật để `probe` giết tiến trình ngay thay vì chờ.
        let (mut writer, reader) = tokio::io::duplex(8);
        let write = async {
            let _ = writer.write_all(b"0123456789").await;
        };
        let cap_hit = Arc::new(AtomicBool::new(false));
        let cap_hit_read = Arc::clone(&cap_hit);
        let (read, ()) = tokio::join!(
            read_capped(reader, 4, Lang::Vi, &cap_hit_read),
            write
        );
        let err = read.unwrap_err();
        assert!(err.to_string().contains("quá lớn"), "{err}");
        assert!(cap_hit.load(Ordering::Relaxed));
    }

    #[cfg(windows)]
    fn pid_alive(pid: u32) -> bool {
        let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
        else {
            return false;
        };
        String::from_utf8_lossy(&out.stdout).lines().any(|line| {
            line.split(',')
                .nth(1)
                .is_some_and(|p| p.trim().trim_matches('"') == pid.to_string())
        })
    }

    /// Huỷ future `probe` (xoá danh sách giữa đợt dò) phải giết tiến trình
    /// con, không để yt-dlp giả ngủ 60 giây thành tiến trình mồ côi.
    #[cfg(windows)]
    #[test]
    fn probe_drop_kills_child_process() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-probe-kill-test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("fake_yt_dlp.rs");
        std::fs::write(
            &src,
            r#"
fn main() {
    if let Ok(p) = std::env::var("FAKE_YTDLP_PID_FILE") {
        let _ = std::fs::write(p, std::process::id().to_string());
    }
    std::thread::sleep(std::time::Duration::from_secs(60));
}
"#,
        )
        .unwrap();
        let fake = base.join("fake-yt-dlp.exe");
        let built = std::process::Command::new("rustc")
            .arg(&src)
            .arg("-o")
            .arg(&fake)
            .status()
            .expect("không chạy được rustc để biên dịch yt-dlp giả");
        assert!(built.success(), "rustc biên dịch yt-dlp giả thất bại");
        let pid_file = base.join("pid.txt");
        std::env::set_var("FAKE_YTDLP_PID_FILE", &pid_file);

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        rt.block_on(async {
            let opts = FetchOptions::default();
            // Future chỉ chạy khi được poll: chờ pid xuất hiện rồi huỷ nó
            // (select! thả future thua ngay khi nhánh chờ thắng).
            let appeared = tokio::select! {
                r = probe(&fake, "https://example.com/x", &opts, Lang::Vi) => {
                    panic!("yt-dlp giả thoát sớm: {r:?}")
                }
                appeared = async {
                    for _ in 0..400 {
                        if pid_file.exists() {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    }
                    pid_file.exists()
                } => appeared,
            };
            assert!(appeared, "yt-dlp giả không ghi pid");
            let pid: u32 = std::fs::read_to_string(&pid_file)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            let mut gone = false;
            for _ in 0..100 {
                if !pid_alive(pid) {
                    gone = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            assert!(gone, "tiến trình yt-dlp {pid} còn sống sau khi huỷ future");
        });
        std::env::remove_var("FAKE_YTDLP_PID_FILE");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn format_label_adds_fps_suffix_from_50fps() {
        assert_eq!(format_label(1080, None, "", None, None), "1080p");
        assert_eq!(format_label(1080, Some(60.0), "", None, None), "1080p60");
        assert_eq!(format_label(1080, Some(59.94), "", None, None), "1080p60");
        assert_eq!(format_label(720, Some(30.0), "", None, None), "720p");
        assert_eq!(
            format_label(1080, Some(60.0), "VP9", Some("webm"), Some("HDR10")),
            "1080p60 · VP9 · HDR10 · webm"
        );
        // SDR/không ext: không thêm hậu tố thừa.
        assert_eq!(
            format_label(1080, None, "AVC", None, Some("SDR")),
            "1080p · AVC"
        );
        assert_eq!(codec_family("av01.0.08M.08"), "AV1");
        assert_eq!(codec_family("hvc1.1.6"), "HEVC");
        assert_eq!(codec_family(""), "");
    }

    #[test]
    fn build_formats_keeps_codecs_and_hdr_separate_at_same_height() {
        // AVC tbr cao nhất không được nuốt VP9/AV1-HDR cùng 1080p.
        let mk = |id: &str, vcodec: &str, tbr: f64, ext: &str, dr: Option<&str>| RawFormat {
            format_id: Some(id.into()),
            height: Some(1080),
            fps: Some(30.0),
            vcodec: Some(vcodec.into()),
            acodec: Some("none".into()),
            tbr: Some(tbr),
            filesize: Some(10_000_000),
            filesize_approx: None,
            ext: Some(ext.into()),
            dynamic_range: dr.map(str::to_string),
        };
        let formats = build_formats(
            vec![
                mk("137", "avc1.640028", 4000.0, "mp4", None),
                mk("248", "vp09.00.40.08", 2000.0, "webm", Some("SDR")),
                mk("399", "av01.0.08M.08", 1500.0, "mp4", Some("HDR10")),
            ],
            None,
            None,
        );
        assert_eq!(formats.len(), 3, "{formats:?}");
        // Cùng bậc 1080p30 SDR: bản đầu danh sách (thứ tự menu như cũ) là AVC,
        // không theo nhãn; mặc định chọn riêng qua `default_format`.
        assert_eq!(formats[0].id, "137", "{formats:?}");
        let labels: Vec<&str> = formats.iter().map(|f| f.label.as_str()).collect();
        assert!(labels.contains(&"1080p · AVC · mp4"), "{labels:?}");
        assert!(labels.contains(&"1080p · VP9 · webm"), "{labels:?}");
        assert!(labels.contains(&"1080p · AV1 · HDR10 · mp4"), "{labels:?}");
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
                ext: None,
                dynamic_range: None,
            },
            RawFormat {
                format_id: Some("136".into()),
                height: Some(1080),
                fps: Some(60.0),
                vcodec: Some("avc1".into()),
                acodec: Some("none".into()),
                tbr: Some(2000.0),
                filesize: Some(20_000_000),
                filesize_approx: None,
                ext: None,
                dynamic_range: None,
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
                ext: None,
                dynamic_range: None,
            },
        ];

        let formats = build_formats(raw, None, None);
        assert_eq!(formats.len(), 1);
        let f = &formats[0];
        assert_eq!(f.id, "137");
        assert_eq!(f.label, "1080p60 · AVC");
        assert_eq!(f.size_bytes, Some(45_000_000));
    }

    #[test]
    fn build_formats_keeps_60fps_variant_separate_from_30fps() {
        // Cùng độ phân giải: bản 60fps bitrate thấp hơn không được bị nuốt
        // bởi bản 30fps bitrate cao — người dùng phải chọn được cả hai.
        let raw = vec![
            RawFormat {
                format_id: Some("248".into()),
                height: Some(1080),
                fps: Some(30.0),
                vcodec: Some("vp09.00.40.08".into()),
                acodec: Some("none".into()),
                tbr: Some(4000.0),
                filesize: Some(30_000_000),
                filesize_approx: None,
                ext: None,
                dynamic_range: None,
            },
            RawFormat {
                format_id: Some("299".into()),
                height: Some(1080),
                fps: Some(60.0),
                vcodec: Some("vp09.00.40.08".into()),
                acodec: Some("none".into()),
                tbr: Some(2000.0),
                filesize: Some(20_000_000),
                filesize_approx: None,
                ext: None,
                dynamic_range: None,
            },
        ];
        let formats = build_formats(raw, None, None);
        assert_eq!(formats.len(), 2, "{formats:?}");
        assert_eq!(formats[0].id, "299");
        assert_eq!(formats[0].label, "1080p60 · VP9");
        assert_eq!(formats[1].id, "248");
        assert_eq!(formats[1].label, "1080p · VP9");
    }

    #[test]
    fn build_formats_groups_49_6fps_as_high_fps() {
        // 49.6 làm tròn thành nhãn "50" nên không được gộp chung bậc với 30fps.
        let mut hi = video("299", "avc1", 1080, 1000.0, Some(1));
        hi.fps = Some(49.6);
        let formats = build_formats(vec![video("137", "avc1", 1080, 4000.0, Some(1)), hi], None, None);
        assert_eq!(formats.len(), 2, "{formats:?}");
        assert_eq!(formats[0].id, "299");
        assert_eq!(formats[0].label, "1080p50 · AVC");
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
            ext: None,
            dynamic_range: None,
        }];
        let formats = build_formats(raw, None, None);
        assert_eq!(formats[0].size_bytes, None);
        assert_eq!(formats[0].label, "720p · AVC");
    }

    #[test]
    fn build_formats_prefix_fallback_and_muxed_no_audio_add() {
        // Chỉ có VP9: lọc "avc" rỗng thì giữ nguyên danh sách thay vì trống.
        // Format muxed (đã có tiếng) không cộng thêm dung lượng âm thanh.
        let raw = vec![
            RawFormat {
                format_id: Some("248".into()),
                height: Some(1080),
                fps: Some(30.0),
                vcodec: Some("vp09.00.40.08".into()),
                acodec: Some("opus".into()),
                tbr: Some(2000.0),
                filesize: Some(30_000_000),
                filesize_approx: None,
                ext: None,
                dynamic_range: None,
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
                ext: None,
                dynamic_range: None,
            },
        ];
        let formats = build_formats(raw, None, Some("avc"));
        assert_eq!(formats.len(), 1);
        assert_eq!(formats[0].id, "248");
        assert_eq!(formats[0].size_bytes, Some(30_000_000));
    }

    fn video(id: &str, vcodec: &str, height: u64, tbr: f64, size: Option<u64>) -> RawFormat {
        RawFormat {
            format_id: Some(id.into()),
            height: Some(height),
            fps: Some(30.0),
            vcodec: Some(vcodec.into()),
            acodec: Some("none".into()),
            tbr: Some(tbr),
            filesize: size,
            filesize_approx: None,
            ext: None,
            dynamic_range: None,
        }
    }

    #[test]
    fn build_formats_estimates_missing_size_from_tbr() {
        // 1000 kbit/s trong 80 giây = 10 MB.
        let formats = build_formats(
            vec![video("614", "vp09", 1080, 1000.0, None)],
            Some(80.0),
            None,
        );
        assert_eq!(formats[0].size_bytes, Some(10_000_000));
        assert!(formats[0].size_is_upper_bound);
    }

    #[test]
    fn build_formats_prefers_exact_size_over_higher_tbr() {
        let formats = build_formats(
            vec![
                video("hls", "vp09", 1080, 5000.0, None),
                video("248", "vp09", 1080, 2000.0, Some(20_000_000)),
            ],
            Some(80.0),
            None,
        );
        assert_eq!(formats.len(), 1);
        assert_eq!(formats[0].id, "248");
        assert!(!formats[0].size_is_upper_bound);
    }

    #[test]
    fn build_formats_lists_every_codec_sorted_by_resolution() {
        let formats = build_formats(
            vec![
                video("136", "avc1", 720, 1000.0, Some(1)),
                video("399", "av01", 1080, 3000.0, Some(1)),
                video("401", "av01", 2160, 9000.0, Some(1)),
                video("248", "vp09", 1080, 4000.0, Some(1)),
                video("313", "vp09", 2160, 8000.0, Some(1)),
                video("137", "avc1", 1080, 2000.0, Some(1)),
            ],
            None,
            None,
        );
        let ids: Vec<&str> = formats.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["313", "401", "137", "248", "399", "136"]);
    }

    #[test]
    fn default_format_picks_highest_resolution_then_vp9_avc() {
        let mk = |id: &str, height: u64, codec: &str, size: u64| FormatOption {
            id: id.into(),
            label: String::new(),
            height,
            fps: Some(30.0),
            size_bytes: Some(size),
            size_is_upper_bound: false,
            codec: codec.into(),
            hdr: false,
        };
        // Thứ tự menu giữ như cũ (AVC trước ở 1080p) nhưng mặc định là VP9,
        // dù AVC dung lượng lớn hơn.
        let formats = build_formats(
            vec![
                video("399", "av01", 1080, 3000.0, Some(1_000_000)),
                video("248", "vp09", 1080, 4000.0, Some(1_000_000)),
                video("137", "avc1", 1080, 2000.0, Some(1_000_000)),
            ],
            None,
            None,
        );
        assert_eq!(formats[0].id, "137", "thứ tự menu: {formats:?}");
        assert_eq!(
            default_format(&formats).map(|f| f.id.as_str()),
            Some("248")
        );
        // Độ phân giải cao nhất thắng codec: 2160p AV1 hơn 1080p VP9; cùng
        // 2160p thì VP9 hơn AV1.
        let formats = vec![
            mk("248", 1080, "VP9", 5),
            mk("401", 2160, "AV1", 30),
            mk("313", 2160, "VP9", 20),
        ];
        assert_eq!(
            default_format(&formats).map(|f| f.id.as_str()),
            Some("313")
        );
        // Không có VP9: AVC trước các codec còn lại.
        let formats = vec![mk("399", 1080, "AV1", 9), mk("137", 1080, "AVC", 1)];
        assert_eq!(
            default_format(&formats).map(|f| f.id.as_str()),
            Some("137")
        );
        assert!(default_format(&[]).is_none());
    }

    #[test]
    fn playlist_items_arg_caps_only_non_single_probes() {
        // Trần thẻ nằm ở bước dò: không giới hạn ở yt-dlp thì playlist khổng lồ
        // vẫn tải+parse toàn bộ JSON phẳng trước khi app cắt xuống 500 thẻ.
        let mut opts = FetchOptions::default();
        assert_eq!(playlist_items_arg(&opts), None);
        opts.playlist_limit = Some(500);
        assert_eq!(playlist_items_arg(&opts).as_deref(), Some("1-500"));
        opts.single = true;
        assert_eq!(playlist_items_arg(&opts), None);
        opts.single = false;
        opts.playlist_limit = Some(0);
        assert_eq!(playlist_items_arg(&opts), None);
    }

    #[test]
    fn friendly_error_points_to_settings_for_login_errors() {
        let msg = friendly_error("ERROR: Sign in to confirm you're not a bot", Lang::Vi);
        assert!(msg.contains("Cài đặt"));
    }

    #[test]
    fn friendly_error_explains_missing_browser_cookie_database() {
        let msg = friendly_error(
            "ERROR: could not find firefox cookies database in \
             'C:\\Users\\Uy\\AppData\\Roaming\\Mozilla\\Firefox\\Profiles'",
            Lang::Vi,
        );
        assert!(msg.contains("cookie"), "{msg}");
        assert!(msg.contains("Cài đặt"), "{msg}");
        assert!(!msg.contains("ERROR"), "{msg}");
    }

    #[test]
    fn build_media_info_normalizes_thumbnail_and_formats() {
        let raw = RawInfo {
            title: Some("Tiêu đề".into()),
            thumbnail: Some("https://i.ytimg.com/vi_webp/abc/hqdefault.webp".into()),
            duration: Some(61.0),
            uploader: Some("Kênh".into()),
            formats: Some(vec![RawFormat {
                format_id: Some("137".into()),
                height: Some(1080),
                fps: Some(30.0),
                vcodec: Some("avc1".into()),
                acodec: Some("none".into()),
                tbr: Some(1.0),
                filesize: Some(10),
                filesize_approx: None,
                ext: None,
                dynamic_range: None,
            }]),
        };
        let mi = build_media_info(raw, &FetchOptions::default());
        assert_eq!(mi.title, "Tiêu đề");
        assert_eq!(mi.thumbnail, "https://i.ytimg.com/vi/abc/hqdefault.jpg");
        assert_eq!(mi.formats.len(), 1);
        assert_eq!(normalize_thumbnail("https://a.com/x.webp".into()), "https://a.com/x.webp");
    }

    #[test]
    fn friendly_error_does_not_turn_geo_tv_into_region_block() {
        let msg = friendly_error("ERROR: geo.tv is unreachable", Lang::Vi);
        assert!(!msg.contains("khu vực"), "{msg}");
        let geo = friendly_error("ERROR: This video is geo-restricted in your country", Lang::Vi);
        assert!(geo.contains("khu vực"), "{geo}");
        let missing = friendly_error("ERROR: HTTP Error 404: Not Found", Lang::Vi);
        assert_eq!(friendly_error("ERROR: HTTP Error 404: Not Found", Lang::En), "Video not found");
        assert!(missing.contains("Không tìm thấy"), "{missing}");
        let file = friendly_error("ERROR: file not found: a.mp4", Lang::Vi);
        assert!(!file.contains("Không tìm thấy video"), "{file}");
    }

    #[test]
    fn json_object_is_found_even_with_log_lines_before_it() {
        let text = "[youtube] Extracting URL\n{\"_type\": \"video\", \"title\": \"x\"}\n";
        let value = parse_json_object(text, Lang::Vi).expect("phải đọc được JSON");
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

    #[test]
    fn playlist_source_dropped_counts_items_cut_at_source() {
        // --playlist-items cắt ở yt-dlp: playlist_count cho tổng thật để báo
        // số mục bị bỏ qua, thay vì chỉ đếm phần ngân sách của app cắt.
        let json = serde_json::json!({"playlist_count": 5000});
        assert_eq!(playlist_source_dropped(&json, 500), 4500);
        assert_eq!(playlist_source_dropped(&json, 5000), 0);
        assert_eq!(playlist_source_dropped(&serde_json::json!({}), 3), 0);
    }
}