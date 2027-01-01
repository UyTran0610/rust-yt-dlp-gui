//! Quản lý các phiên tải: chạy yt-dlp, theo dõi tiến trình, hủy và chuyển file ra thư mục lưu.

use anyhow::Result;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::io::BufReader;
use tokio::process::{Child, Command};

use crate::i18n::Lang;
use crate::info::friendly_error;
use crate::jsruntime::{self, JsRuntimeKind};
use crate::paths;
use crate::paths::split_name;
use crate::settings::{
    CookieSource, JsRuntimeChoice, Settings, SponsorBlockMode, DEFAULT_SPONSORBLOCK_CATEGORIES,
};

/// Bộ đếm đặt tên file tạm khi chép file: hai lượt chép song song cùng đích
/// không được dùng chung một file tạm rồi ghi trộn nội dung vào nhau.
static COPY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Số phiên tải được chạy đồng thời. Các phiên còn lại giữ trạng thái
/// "Đang chờ" và vẫn huỷ được.
pub const MAX_CONCURRENT_DOWNLOADS: usize = 3;

/// Trần probe song song: đợt dò 4 thẻ chỉ chạy 2 tiến trình một lúc thay vì
/// chiếm hết ngân sách rồi bắt lượt tải vừa bấm phải xếp hàng sau. Lượt tải
/// không cần ô riêng: `SchedulerState::running` đã chặn ở cùng trần 3.
const MAX_PROBE_SUBPROCESSES: usize = 2;

pub(crate) fn probe_slots() -> &'static Arc<tokio::sync::Semaphore> {
    static SLOTS: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    SLOTS.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(MAX_PROBE_SUBPROCESSES)))
}

/// yt-dlp hỗ trợ cờ `--js-runtimes` từ bản này trở đi.
pub const JS_RUNTIMES_MIN_VERSION: &str = "2025.11.12";

/// Khoảng chờ mặc định khi bật "Chờ tới khi livestream mở màn" (giây).
/// yt-dlp bắt buộc `--wait-for-video` có giá trị `MIN[-MAX]`.
const WAIT_FOR_VIDEO_RANGE: &str = "10-60";

/// Mẫu tên file mặc định của yt-dlp.
///
/// Tiêu đề bị cắt còn 100 byte để không vượt giới hạn đường dẫn của Windows,
/// kèm `id` của video để tên file không trùng nhau giữa các video cùng tiêu đề.
pub const DEFAULT_FILENAME_TEMPLATE: &str = "%(title).100B [%(id)s].%(ext)s";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatMode {
    Video,
    Audio,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobStatus {
    Queued,
    Downloading,
    Merging,
    Done,
    Error,
    Cancelled,
}

impl JobStatus {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (JobStatus::Queued, Lang::Vi) => "Đang chờ",
            (JobStatus::Queued, Lang::En) => "Queued",
            (JobStatus::Downloading, Lang::Vi) => "Đang tải",
            (JobStatus::Downloading, Lang::En) => "Downloading",
            (JobStatus::Merging, Lang::Vi) => "Đang xử lý",
            (JobStatus::Merging, Lang::En) => "Processing",
            (JobStatus::Done, Lang::Vi) => "Hoàn tất",
            (JobStatus::Done, Lang::En) => "Done",
            (JobStatus::Error, Lang::Vi) => "Lỗi",
            (JobStatus::Error, Lang::En) => "Error",
            (JobStatus::Cancelled, Lang::Vi) => "Đã huỷ",
            (JobStatus::Cancelled, Lang::En) => "Cancelled",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub url: String,
    pub title: String,
    pub mode: FormatMode,
    pub format_id: Option<String>,
    /// Tuỳ chọn lúc bấm tải — chụp tại thời điểm xếp hàng, không đọc lại
    /// cài đặt mới khi phiên tới lượt chạy.
    pub options: Settings,
    pub status: JobStatus,
    pub percent: f32,
    /// Tổng số byte đã tải (cộng dồn qua các luồng).
    pub downloaded: u64,
    /// Tổng dung lượng dự kiến (cộng dồn qua các luồng).
    pub total: u64,
    pub speed: f64,
    /// Số giây còn lại ước tính (theo luồng hiện tại).
    pub eta: u64,
    pub error: Option<String>,
    pub filename: Option<String>,
    pub path: Option<PathBuf>,
    /// Luồng đang tải: 0 = luồng đầu (video), 1 = luồng sau (âm thanh).
    pub stream_index: u8,
    /// Byte đã tải của luồng hiện tại.
    pub stream_downloaded: u64,
    /// Tổng dung lượng của luồng hiện tại.
    pub stream_total: u64,
    /// Byte đã chốt của các luồng trước đó.
    pub done_bytes: u64,
    /// Tổng dung lượng đã chốt của các luồng trước đó.
    pub done_total: u64,
    /// Luồng hiện tại đã báo `finished` — lượt `downloading` kế tiếp với số
    /// byte tụt xuống là luồng mới, kể cả khi `total_bytes_estimate` chưa chạm.
    pub stream_finished: bool,
}

impl Job {
    /// Tên giai đoạn hiển thị cho người dùng.
    ///
    /// Video tải gồm hai luồng nối tiếp (video rồi âm thanh) nên cần nói rõ
    /// đang ở luồng nào, tránh nhảy thanh tiến trình về 0% giữa chừng.
    pub fn stream_label(&self) -> &'static str {
        // Ngôn ngữ chụp lúc xếp hàng (options), không theo UI hiện tại.
        let lang = self.options.language;
        match self.mode {
            FormatMode::Audio => match lang {
                Lang::Vi => "Đang tải âm thanh",
                Lang::En => "Downloading audio",
            },
            FormatMode::Video => {
                if self.stream_index == 0 {
                    match lang {
                        Lang::Vi => "Đang tải video",
                        Lang::En => "Downloading video",
                    }
                } else {
                    match lang {
                        Lang::Vi => "Đang tải âm thanh",
                        Lang::En => "Downloading audio",
                    }
                }
            }
        }
    }
}

/// Cấu hình dùng chung cho các phiên tải (đường dẫn công cụ + thư mục lưu).
#[derive(Clone)]
pub struct ToolConfig {
    pub ytdlp: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    /// Phiên bản yt-dlp đang dùng — quyết định có truyền cờ mới hay không.
    pub ytdlp_version: Option<String>,
    pub output_dir: PathBuf,
}

// Tuỳ chọn tải nằm ngay trên Settings (xem settings.rs): Job chụp một bản
// Settings lúc xếp hàng nên không cần struct song song thứ hai.

impl Settings {
    fn build_args(
        &self,
        mode: FormatMode,
        format_id: Option<&str>,
        ytdlp_version: Option<&str>,
    ) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        match mode {
            FormatMode::Audio => match self.audio_format.yt_dlp_format() {
                Some(fmt) => {
                    args.push("-x".into());
                    args.push("--audio-format".into());
                    args.push(fmt.into());
                    if fmt == "mp3" {
                        args.push("--audio-quality".into());
                        args.push(self.mp3_quality.audio_quality().into());
                    }
                }
                None => {
                    // Giữ nguyên bản gốc: không mã hoá lại nên không cần ffmpeg.
                    args.push("-f".into());
                    args.push("bestaudio/best".into());
                }
            },
            FormatMode::Video => {
                let audio = self.video_codec.audio_selector();
                let selector = match format_id.filter(|id| {
                    // `/` và `[...]` là cú pháp chọn định dạng của yt-dlp:
                    // id lạ ghép thô sẽ tải định dạng khác chip người dùng chọn.
                    !id.is_empty()
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                }) {
                    // Ngoặc nhóm: ghép video + âm thanh, nếu ghép không được
                    // (format đã có sẵn âm thanh) thì lấy đúng format đã chọn
                    // — không rơi về "best" và tải nhầm chất lượng khác.
                    Some(fid) => format!("({fid}+{audio})/{fid}"),
                    None => format!("{}+{audio}/best", self.video_codec.video_selector()),
                };
                args.push("-f".into());
                args.push(selector);
                args.push("--merge-output-format".into());
                args.push(self.video_container.yt_dlp_format().into());
            }
        }

        if let Some(rate) = normalize_rate_limit(Settings::trimmed(&self.rate_limit)) {
            args.push("--limit-rate".into());
            args.push(rate);
        }

        if self.embed_subtitles {
            args.push("--embed-subs".into());
        }
        if self.subtitle_separate {
            args.push("--write-subs".into());
        }
        if self.subtitle_auto {
            args.push("--write-auto-subs".into());
        }
        if let Some(langs) = self.effective_subtitle_langs() {
            args.push("--sub-langs".into());
            args.push(langs);
        }
        if let Some(fmt) = Settings::trimmed(&self.convert_subs) {
            args.push("--convert-subs".into());
            args.push(fmt);
        }

        if self.embed_thumbnail {
            args.push("--embed-thumbnail".into());
        }
        if self.embed_metadata {
            args.push("--embed-metadata".into());
        }
        if self.embed_chapters {
            args.push("--embed-chapters".into());
        }

        match self.sponsorblock {
            SponsorBlockMode::Off => {}
            SponsorBlockMode::Remove => {
                let cats = Settings::trimmed(&self.sponsorblock_categories)
                    .unwrap_or_else(|| DEFAULT_SPONSORBLOCK_CATEGORIES.to_string());
                args.push("--sponsorblock-remove".into());
                args.push(cats);
            }
            SponsorBlockMode::Mark => {
                let cats = Settings::trimmed(&self.sponsorblock_categories)
                    .unwrap_or_else(|| DEFAULT_SPONSORBLOCK_CATEGORIES.to_string());
                args.push("--sponsorblock-mark".into());
                args.push(cats);
            }
        }

        if let Some(section) = Settings::trimmed(&self.download_sections) {
            args.push("--download-sections".into());
            args.push(section);
            args.push("--force-keyframes-at-cuts".into());
        }
        if self.split_chapters {
            args.push("--split-chapters".into());
        }

        if self.concurrent_fragments > 0 {
            args.push("-N".into());
            args.push(self.concurrent_fragments.to_string());
        }

        if self.download_archive {
            args.push("--download-archive".into());
            args.push(paths::archive_file().to_string_lossy().to_string());
        }

        if self.live_from_start {
            args.push("--live-from-start".into());
        }
        if self.wait_for_video {
            args.push("--wait-for-video".into());
            args.push(WAIT_FOR_VIDEO_RANGE.into());
        }

        if let Some(filters) = Settings::trimmed(&self.match_filters) {
            args.push("--match-filters".into());
            args.push(filters);
        }

        // Cookie/proxy/JS runtime đi ở cuối qua `shared_ytdlp_args` — cùng
        // một chỗ dựng với `info::probe` để dò và tải không bao giờ lệch.
        args.extend(shared_ytdlp_args(
            &self.cookie_source,
            &self.cookies_file,
            &self.proxy,
            self.js_runtime,
            ytdlp_version,
            &self.extra_args(),
        ));
        args
    }
}

/// Cờ JS runtime (`--js-runtimes …`) cho một lựa chọn, nếu yt-dlp đủ mới và
/// máy thật sự có runtime đó.
pub fn js_runtime_args(choice: JsRuntimeChoice, ytdlp_version: Option<&str>) -> Vec<String> {
    if !version_at_least(ytdlp_version, JS_RUNTIMES_MIN_VERSION) {
        return Vec::new();
    }
    // yt-dlp >= 2025.11.12 tự bật deno trên PATH: tắt hẳn khi người dùng chọn None.
    if choice == JsRuntimeChoice::None {
        return vec!["--no-js-runtimes".into()];
    }
    let Some(runtime) = jsruntime::resolve(choice) else {
        return Vec::new();
    };
    let mut args = Vec::new();
    if runtime.kind != JsRuntimeKind::Deno {
        // yt-dlp bật sẵn deno; phải tắt trước khi bật runtime khác.
        args.push("--no-js-runtimes".into());
    }
    args.push("--js-runtimes".into());
    args.push(runtime.js_runtimes_arg());
    args
}

/// Tham số dùng chung cho cả dò thông tin lẫn tải: cookie, proxy, JS runtime.
pub fn shared_ytdlp_args(
    cookie_source: &CookieSource,
    cookies_file: &Option<String>,
    proxy: &Option<String>,
    js_choice: JsRuntimeChoice,
    ytdlp_version: Option<&str>,
    extra: &[String],
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    // File cookies.txt thắng trình duyệt: gửi cả hai thì lỗi trích cookie
    // trình duyệt là chí tử, file hợp lệ không cứu được.
    if let Some(file) = Settings::trimmed(cookies_file) {
        args.push("--cookies".into());
        args.push(file);
    } else if let Some(browser) = cookie_source.browser() {
        args.push("--cookies-from-browser".into());
        args.push(browser.into());
    }
    if let Some(proxy) = Settings::trimmed(proxy) {
        args.push("--proxy".into());
        args.push(proxy);
    }
    args.extend(js_runtime_args(js_choice, ytdlp_version));
    // Tham số người dùng tự thêm đi cuối: cờ lặp lại của yt-dlp thắng ở lần cuối.
    args.extend(extra.iter().cloned());
    args
}

/// Chuẩn hoá giới hạn tốc độ: chỉ có số (ví dụ "2") thì hiểu là MB/giây.
///
/// yt-dlp hiểu số trần là byte/giây, nên "2" sẽ chậm như rùa. Ô nhập ghi rõ
/// đơn vị là MB/giây nên tự thêm hậu tố "M" cho người dùng.
pub fn normalize_rate_limit(value: Option<String>) -> Option<String> {
    value.map(|v| {
        let v = v.trim().to_string();
        let numeric = !v.is_empty()
            && v.chars().all(|c| c.is_ascii_digit() || c == '.')
            && v.chars().any(|c| c.is_ascii_digit());
        if numeric {
            format!("{v}M")
        } else {
            v
        }
    })
}

// Không còn mapper Settings → options: Job lưu thẳng Settings và build_args/
// shared_ytdlp_args tự trim/normalize như trước.

/// Lời giải thích khi yt-dlp thoát 0 mà không có file nào: thường là bị
/// archive/lọc bỏ qua, không phải lỗi — nói rõ cách mở lại.
fn empty_result_message(options: &Settings) -> String {
    let archive = options.download_archive;
    let filtered = Settings::trimmed(&options.match_filters).is_some();
    match (options.language, archive, filtered) {
        (Lang::Vi, true, true) => "Video bị bỏ qua vì đã tải trước đây hoặc không khớp bộ lọc. \
            Tắt “Bỏ qua video đã tải trước đây” hoặc sửa Bộ lọc video trong Cài đặt để tải lại"
            .into(),
        (Lang::En, true, true) => "The video was skipped because it was downloaded before or doesn't match the filter. \
            Turn off “Skip previously downloaded videos” or fix the video filter in Settings to retry"
            .into(),
        (Lang::Vi, true, false) => "Video đã có trong danh sách đã tải trước đây nên bị bỏ qua. \
            Tắt “Bỏ qua video đã tải trước đây” trong Cài đặt để tải lại"
            .into(),
        (Lang::En, true, false) => "The video is already in your downloaded list, so it was skipped. \
            Turn off “Skip previously downloaded videos” in Settings to retry"
            .into(),
        (Lang::Vi, false, true) => "Video không khớp bộ lọc nên bị bỏ qua. \
            Sửa hoặc xoá Bộ lọc video trong Cài đặt để tải lại"
            .into(),
        (Lang::En, false, true) => "The video doesn't match the filter, so it was skipped. \
            Fix or clear the video filter in Settings to retry"
            .into(),
        (Lang::Vi, false, false) => "Tải xong nhưng không tìm thấy file kết quả".into(),
        (Lang::En, false, false) => "Download finished but no result file was found".into(),
    }
}

/// Các nhóm số trong chuỗi phiên bản: "2025.11.12" → [2025, 11, 12].
/// Chữ dính liền số ("N129635", "v1.2") vẫn lấy được phần số; nhóm quá lớn
/// cho `u64` được giữ ở mức tối đa thay vì bị loại khỏi danh sách.
pub(crate) fn version_numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or(u64::MAX))
        .collect()
}

/// Phiên bản yt-dlp đang dùng có đủ mới để dùng cờ `min` không.
///
/// Không rõ phiên bản → coi như không đủ mới (bỏ qua cờ mới cho an toàn).
fn version_at_least(current: Option<&str>, min: &str) -> bool {
    let Some(cur) = current else { return false };
    version_numbers(cur) >= version_numbers(min)
}

#[derive(Clone)]
enum Spawner {
    /// Runtime riêng (app GUI tự tạo một runtime).
    Runtime(Arc<tokio::runtime::Runtime>),
    /// Runtime hiện tại (dùng trong chế độ kiểm tra, đã nằm trong `block_on`).
    Current,
}

impl Spawner {
    fn spawn<F>(&self, fut: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        match self {
            Spawner::Runtime(rt) => {
                rt.spawn(fut);
            }
            Spawner::Current => {
                tokio::spawn(fut);
            }
        }
    }
}

#[derive(Default)]
struct SchedulerState {
    running: usize,
    pending: VecDeque<String>,
}

/// Trả ô chạy khi task tải kết thúc bằng mọi đường, kể cả panic trong
/// `run_job` — nếu không bộ đếm kẹt lại và hàng chờ không bao giờ chạy tiếp.
struct SchedGuard {
    sched: Arc<Mutex<SchedulerState>>,
    ctx: RunCtx,
}

impl Drop for SchedGuard {
    fn drop(&mut self) {
        if let Ok(mut sched) = self.sched.lock() {
            sched.running = sched.running.saturating_sub(1);
        }
        // Lên lịch lại ngay trong Drop: panic trong `run_job` unwind qua cả
        // lời gọi schedule() sau block guard, hàng chờ không được nối tiếp.
        self.ctx.schedule();
    }
}

pub struct JobManager {
    pub jobs: Arc<Mutex<Vec<Job>>>,
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    config: Arc<Mutex<ToolConfig>>,
    options: Arc<Mutex<Settings>>,
    sched: Arc<Mutex<SchedulerState>>,
    spawner: Spawner,
}

impl JobManager {
    pub fn new(rt: Arc<tokio::runtime::Runtime>, config: ToolConfig) -> Self {
        Self::with_spawner(Spawner::Runtime(rt), config)
    }

    /// Dùng runtime tokio hiện tại (phải được gọi bên trong một runtime).
    pub fn new_current(config: ToolConfig) -> Self {
        Self::with_spawner(Spawner::Current, config)
    }

    fn with_spawner(spawner: Spawner, config: ToolConfig) -> Self {
        Self {
            jobs: Arc::new(Mutex::new(Vec::new())),
            children: Arc::new(Mutex::new(HashMap::new())),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
            config: Arc::new(Mutex::new(config)),
            options: Arc::new(Mutex::new(Settings::default())),
            sched: Arc::new(Mutex::new(SchedulerState::default())),
            spawner,
        }
    }

    /// Chỉ đổi đường dẫn yt-dlp, giữ nguyên ffmpeg và thư mục lưu. Đường dẫn
    /// riêng chưa kiểm tra không bao giờ vào đây (xem `sync_manager_tools`):
    /// job đã xếp hàng đọc config lúc bắt đầu chạy, không phải lúc bấm tải.
    pub fn set_ytdlp_path(&self, ytdlp: PathBuf) {
        if let Ok(mut cur) = self.config.lock() {
            cur.ytdlp = ytdlp;
        }
    }

    /// Chỉ đổi đường dẫn ffmpeg (`None` = chưa có), giữ nguyên yt-dlp/thư mục lưu.
    pub fn set_ffmpeg_path(&self, ffmpeg: Option<PathBuf>) {
        if let Ok(mut cur) = self.config.lock() {
            cur.ffmpeg = ffmpeg;
        }
    }

    #[cfg(test)]
    pub(crate) fn ytdlp_path(&self) -> PathBuf {
        self.config
            .lock()
            .map(|c| c.ytdlp.clone())
            .unwrap_or_else(|_| crate::ytdlp::managed_path())
    }

    #[cfg(test)]
    pub(crate) fn ffmpeg_path(&self) -> Option<PathBuf> {
        self.config.lock().ok().and_then(|c| c.ffmpeg.clone())
    }

    pub fn set_ytdlp_version(&self, version: Option<String>) {
        if let Ok(mut cur) = self.config.lock() {
            cur.ytdlp_version = version;
        }
    }

    /// Chỉ đổi thư mục lưu, giữ nguyên đường dẫn công cụ.
    pub fn set_output_dir(&self, dir: PathBuf) {
        if let Ok(mut cur) = self.config.lock() {
            cur.output_dir = dir;
        }
    }

    pub fn set_options(&self, options: Settings) {
        if let Ok(mut cur) = self.options.lock() {
            *cur = options;
        }
    }

    pub fn find(&self, id: &str) -> Option<Job> {
        self.jobs
            .lock()
            .ok()
            .and_then(|jobs| jobs.iter().find(|j| j.id == id).cloned())
    }

    /// Trạng thái của một job (không copy cả job — gọi mỗi khung hình).
    pub fn status_of(&self, id: &str) -> Option<JobStatus> {
        self.jobs
            .lock()
            .ok()
            .and_then(|jobs| jobs.iter().find(|j| j.id == id).map(|j| j.status))
    }

    /// Trạng thái của nhiều job trong một lần khoá (thay vì khoá lặp theo
    /// từng thẻ khi liệt kê hàng loạt).
    pub fn statuses(&self, ids: &[String]) -> HashMap<String, JobStatus> {
        if ids.is_empty() {
            return HashMap::new();
        }
        let wanted: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .filter(|j| wanted.contains(j.id.as_str()))
                    .map(|j| (j.id.clone(), j.status))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Job này còn tiến trình con đang chạy không.
    pub fn has_child(&self, id: &str) -> bool {
        self.children
            .lock()
            .map(|children| children.contains_key(id))
            .unwrap_or(false)
    }

    /// Chờ job thật sự dừng (không còn tiến trình con) rồi quên nó — dùng khi
    /// thẻ bị xoá lúc đang tải: `cancel` đặt trạng thái Cancelled ngay nhưng
    /// tiến trình vẫn đang dọn dẹp, quên sớm sẽ làm mất cờ đã-huỷ giữa chừng.
    pub fn forget_when_finished(&self, id: String) {
        let this = self.clone_shallow();
        self.spawner.spawn(async move {
            for _ in 0..600 {
                if !this.has_child(&id)
                    && !matches!(
                        this.status_of(&id),
                        Some(JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging)
                    )
                {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            this.forget(&id);
        });
    }

    fn clone_shallow(&self) -> Self {
        Self {
            jobs: Arc::clone(&self.jobs),
            children: Arc::clone(&self.children),
            cancelled: Arc::clone(&self.cancelled),
            config: Arc::clone(&self.config),
            options: Arc::clone(&self.options),
            sched: Arc::clone(&self.sched),
            spawner: self.spawner.clone(),
        }
    }

    /// Quên một job đã kết thúc (Done/Error/Cancelled) để danh sách job không phình mãi.
    pub fn forget(&self, id: &str) {
        let terminal = match self.status_of(id) {
            Some(status) => matches!(
                status,
                JobStatus::Done | JobStatus::Error | JobStatus::Cancelled
            ),
            None => true,
        };
        if !terminal {
            return;
        }
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.retain(|j| j.id != id);
        }
        if let Ok(mut set) = self.cancelled.lock() {
            set.remove(id);
        }
    }

    /// Bắt đầu một phiên tải, trả về id của job.
    ///
    /// Nếu đã có `MAX_CONCURRENT_DOWNLOADS` phiên đang chạy thì phiên mới ở
    /// trạng thái "Đang chờ" và sẽ tự chạy khi có chỗ trống.
    pub fn start(
        &self,
        url: String,
        title: String,
        mode: FormatMode,
        format_id: Option<String>,
    ) -> String {
        let id = new_id();
        let options = self
            .options
            .lock()
            .map(|o| o.clone())
            .unwrap_or_default();
        let job = Job {
            id: id.clone(),
            url: url.clone(),
            title: title.clone(),
            mode,
            format_id: format_id.clone(),
            options,
            status: JobStatus::Queued,
            percent: 0.0,
            downloaded: 0,
            total: 0,
            speed: 0.0,
            eta: 0,
            error: None,
            filename: None,
            path: None,
            stream_index: 0,
            stream_downloaded: 0,
            stream_total: 0,
            done_bytes: 0,
            done_total: 0,
            stream_finished: false,
        };
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.push(job);
        }

        if let Ok(mut sched) = self.sched.lock() {
            sched.pending.push_back(id.clone());
        }

        self.schedule();
        id
    }

    /// Huỷ đồng bộ: chờ taskkill xong mới về. Chỉ dùng khi thoát app, nơi
    /// tiến trình phải chết trước khi cửa sổ đóng.
    pub fn cancel(&self, id: &str) {
        self.cancel_inner(id, false);
    }

    /// Huỷ từ luồng UI: đánh dấu huỷ ngay nhưng việc chờ taskkill chạy ở
    /// luồng riêng, tránh cửa sổ đơ tới khi taskkill thoát.
    pub fn cancel_background(&self, id: &str) {
        self.cancel_inner(id, true);
    }

    fn cancel_inner(&self, id: &str, background: bool) {
        if let Ok(mut set) = self.cancelled.lock() {
            set.insert(id.to_string());
        }
        if let Ok(mut sched) = self.sched.lock() {
            sched.pending.retain(|pending| pending != id);
        }
        // Lấy pid rồi thả khoá trước khi chờ taskkill: `run_job` cần khoá này
        // để gỡ child sau khi pipe đóng. `kill_tree` chờ xong trong lúc cha
        // còn sống rồi mới `start_kill` làm dự phòng.
        let pid = self
            .children
            .lock()
            .ok()
            .and_then(|children| children.get(id).and_then(|c| c.id()));
        if background {
            if let Some(pid) = pid {
                // Thứ tự kill_tree → start_kill giữ nguyên trong luồng nền:
                // chạy start_kill trước sẽ giết cha, taskkill mất đích.
                let children = Arc::clone(&self.children);
                let job_id = id.to_string();
                std::thread::spawn(move || {
                    crate::proc::kill_tree(pid);
                    if let Ok(mut children) = children.lock() {
                        if let Some(child) = children.get_mut(&job_id) {
                            let _ = child.start_kill();
                        }
                    }
                });
            }
        } else {
            if let Some(pid) = pid {
                crate::proc::kill_tree(pid);
            }
            if let Ok(mut children) = self.children.lock() {
                if let Some(child) = children.get_mut(id) {
                    let _ = child.start_kill();
                }
            }
        }
        self.update(id, |job| {
            if job.status != JobStatus::Done {
                job.status = JobStatus::Cancelled;
                job.error = None;
            }
        });
    }

    pub fn update<F: FnOnce(&mut Job)>(&self, id: &str, f: F) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
                f(job);
            }
        }
    }

    fn schedule(&self) {
        let ctx = RunCtx {
            jobs: Arc::clone(&self.jobs),
            children: Arc::clone(&self.children),
            cancelled: Arc::clone(&self.cancelled),
            config: Arc::clone(&self.config),
            sched: Arc::clone(&self.sched),
            spawner: self.spawner.clone(),
        };
        ctx.schedule();
    }
}

#[derive(Clone)]
struct RunCtx {
    jobs: Arc<Mutex<Vec<Job>>>,
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    config: Arc<Mutex<ToolConfig>>,
    sched: Arc<Mutex<SchedulerState>>,
    spawner: Spawner,
}

impl RunCtx {
    fn patch(&self, id: &str, f: impl FnOnce(&mut Job)) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
                f(job);
            }
        }
    }

    fn is_cancelled(&self, id: &str) -> bool {
        self.cancelled
            .lock()
            .map(|s| s.contains(id))
            .unwrap_or(false)
    }

    fn job_params(
        &self,
        id: &str,
    ) -> Option<(String, String, FormatMode, Option<String>, Settings)> {
        let jobs = self.jobs.lock().ok()?;
        jobs.iter().find(|j| j.id == id).map(|j| {
            (
                j.url.clone(),
                j.title.clone(),
                j.mode,
                j.format_id.clone(),
                j.options.clone(),
            )
        })
    }

    fn schedule(&self) {
        loop {
            let next = {
                let Ok(mut sched) = self.sched.lock() else {
                    return;
                };
                if sched.running >= MAX_CONCURRENT_DOWNLOADS {
                    return;
                }
                match sched.pending.pop_front() {
                    Some(id) => {
                        sched.running += 1;
                        Some(id)
                    }
                    None => None,
                }
            };
            let Some(id) = next else {
                return;
            };

            if self.is_cancelled(&id) {
                self.patch(&id, |j| j.status = JobStatus::Cancelled);
                self.release_slot();
                continue;
            }

            let Some((url, title, mode, format_id, options)) = self.job_params(&id) else {
                self.release_slot();
                continue;
            };

            let ctx = self.clone();
            let task_id = id.clone();
            self.spawner.spawn(async move {
                {
                    let _guard = SchedGuard {
                        sched: Arc::clone(&ctx.sched),
                        ctx: ctx.clone(),
                    };
                    run_job(ctx.clone(), task_id, url, title, mode, format_id, options).await;
                }
                // Guard phải thả slot trước: gọi schedule() trong lúc guard còn
                // sống thì bộ đếm vẫn đủ 3 chỗ, job chờ bị bỏ rơi vĩnh viễn nếu
                // cả 3 job cùng kết thúc trong cùng một khoảnh khắc.
                ctx.schedule();
            });
        }
    }

    fn release_slot(&self) {
        if let Ok(mut sched) = self.sched.lock() {
            sched.running = sched.running.saturating_sub(1);
        }
    }
}

async fn run_job(
    ctx: RunCtx,
    id: String,
    url: String,
    title: String,
    mode: FormatMode,
    format_id: Option<String>,
    options: Settings,
) {
    let lang = options.language;
    // Đã huỷ trước khi kịp chạy (huỷ lúc còn trong hàng chờ của scheduler):
    // dừng ngay, không tạo thư mục tạm hay tiến trình con.
    if ctx.is_cancelled(&id) {
        ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
        return;
    }
    let config = ctx
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_else(|_| ToolConfig {
            ytdlp: PathBuf::from("yt-dlp"),
            ffmpeg: None,
            ytdlp_version: None,
            output_dir: paths::default_output_dir(),
        });

    // Thư mục tạm cùng ổ với thư mục lưu: khác ổ với app thì nằm trong thư
    // mục lưu để chuyển file ra chỉ là rename, không chép lại hàng GB.
    // Thư mục lưu chỉ-đọc/thiếu quyền: lùi về tmp cạnh exe như trước để job
    // vẫn tải được và cất recovered ở đó thay vì chết trước khi tải.
    let primary_root = paths::tmp_root_for(&config.output_dir);
    let fallback_root = (primary_root != paths::tmp_dir()).then(paths::tmp_dir);
    // Thư mục tạm theo khoá ổn định (URL + format + template) thay vì id job:
    // tải lại sau lỗi dùng lại file `.part` dở dang để resume. Hai job cùng
    // khoá chạy song song thì job sau lấy thư mục riêng theo id, tránh hai
    // yt-dlp cùng ghi một file dở dang.
    let resume_dir = resume_key(&url, mode, format_id.as_deref(), &options);
    // Giữ chỗ ngay trong cùng khoá jobs: job xếp sau thấy trạng thái
    // Downloading của job này và lấy thư mục riêng, kể cả khi job này chưa
    // tới chỗ đặt Downloading sau khi spawn tiến trình con.
    let dir_name = if ctx.jobs.lock().is_ok_and(|mut jobs| {
        let conflict = jobs.iter().any(|j| {
            j.id != id
                && matches!(j.status, JobStatus::Downloading | JobStatus::Merging)
                && resume_key(&j.url, j.mode, j.format_id.as_deref(), &j.options) == resume_dir
        });
        if !conflict {
            if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
                job.status = JobStatus::Downloading;
            }
        }
        conflict
    }) {
        format!("{resume_dir}-{id}")
    } else {
        resume_dir
    };
    let (tmp_dir, recovered_dir, mut resume_lock) =
        match prepare_job_tmp(&primary_root, fallback_root.as_deref(), &dir_name).await {
            Ok(v) => v,
            Err(e) => {
                ctx.patch(&id, |j| {
                    j.status = JobStatus::Error;
                    j.error = Some(lang.download_dir_create_failed(e));
                });
                return;
            }
        };
    let mut cmd = Command::new(&config.ytdlp);
    // Cấu hình người dùng bị bỏ qua: cài đặt trong app là nguồn sự thật duy
    // nhất — dùng chung thiết lập với `info::probe` (`apply_base`).
    crate::info::apply_base(&mut cmd);
    cmd.arg("--no-playlist")
        .arg("--newline")
        .arg("--no-warnings")
        .arg("--progress-template")
        .arg("download:__DL__|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s")
        .arg("--progress-template")
        .arg("postprocess:__PP__|%(progress.status)s");

    // Mẫu tên file: mặc định yt-dlp đặt tên theo tiêu đề trong thư mục tạm,
    // sau đó app sẽ đổi tên khi chuyển file ra thư mục lưu.
    let template = options
        .filename_template
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let out_name = sanitize_template_path(template.unwrap_or(DEFAULT_FILENAME_TEMPLATE));
    cmd.arg("-o").arg(tmp_dir.join(out_name));

    let extra_args = options.build_args(
        mode,
        format_id.as_deref(),
        config.ytdlp_version.as_deref(),
    );
    cmd.args(&extra_args);

    if let Some(ffmpeg) = config.ffmpeg.as_ref() {
        if let Some(dir) = ffmpeg.parent() {
            cmd.arg("--ffmpeg-location").arg(dir);
        }
    }

    // `--` trước URL: URL không bao giờ bị đọc thành tuỳ chọn.
    cmd.arg("--").arg(&url);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some(lang.run_ytdlp_failed(e));
            });
            return;
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Ok(mut map) = ctx.children.lock() {
        map.insert(id.clone(), child);
    }

    if ctx.is_cancelled(&id) {
        // Gỡ child khỏi map và giết cả cây (drop một mình chỉ giết tiến
        // trình cha PyInstaller), rồi dọn thư mục tạm.
        let taken = ctx
            .children
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&id));
        if let Some(child) = taken {
            if let Some(pid) = child.id() {
                crate::proc::kill_tree_async(pid).await;
            }
            drop(child);
        }
        ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
        remove_job_tmp(&tmp_dir, &mut resume_lock).await;
        return;
    }

    ctx.patch(&id, |j| {
        j.status = JobStatus::Downloading;
        j.percent = 0.0;
    });

    // Đọc stderr song song để không bị nghẽn buffer.
    //
    // Đọc theo byte rồi giải mã "lossy" (thay ký tự hỏng), không dùng `lines()`:
    // `lines()` đòi UTF-8 hợp lệ và sẽ dừng đọc khi gặp byte lỗi — lúc đó ống
    // pipe bị đóng và yt-dlp chết với "OSError: [Errno 22] Invalid argument".
    let stderr_buf = Arc::new(Mutex::new(String::new()));
    let stderr_task = {
        let buf = Arc::clone(&stderr_buf);
        tokio::spawn(async move {
            if let Some(stderr) = stderr {
                let mut reader = BufReader::new(stderr);
                let mut pending: Vec<u8> = Vec::new();
                while let Some(frag) = next_line_or_cap(&mut reader, &mut pending).await {
                    if let Ok(mut b) = buf.lock() {
                        b.push_str(&String::from_utf8_lossy(&frag));
                        trim_stderr_front(&mut b);
                    }
                }
            }
        })
    };

    // Đọc stdout: tiến trình + trạng thái (xem chú thích ở phần đọc stderr).
    if let Some(stdout) = stdout {
        let mut reader = BufReader::new(stdout);
        // `pending` giữ đầu dòng dở dang qua timeout: xoá mỗi vòng như trước
        // sẽ mất phần đầu của dòng đến chậm từng phần.
        let mut pending: Vec<u8> = Vec::new();
        loop {
            // Pipe treo khi tiến trình con giữ stdout mở sau khi cha chết:
            // đã huỷ thì không chờ vô hạn, giết cây rồi thoát vòng đọc.
            let frag = match tokio::time::timeout(
                std::time::Duration::from_millis(500),
                next_line_or_cap(&mut reader, &mut pending),
            )
            .await
            {
                Ok(Some(frag)) => frag,
                Ok(None) => break,
                Err(_) => {
                    if ctx.is_cancelled(&id) {
                        let pid = ctx
                            .children
                            .lock()
                            .ok()
                            .and_then(|map| map.get(&id).and_then(|c| c.id()));
                        if let Some(pid) = pid {
                            crate::proc::kill_tree_async(pid).await;
                        }
                        break;
                    }
                    // Tiến trình cha đã thoát nhưng tiến trình con (ffmpeg)
                    // giữ pipe stdout mở: EOF không bao giờ tới, vòng đọc phải
                    // tự thoát theo trạng thái con thay vì chờ vô hạn.
                    let exited = ctx.children.lock().is_ok_and(|mut map| {
                        map.get_mut(&id)
                            .is_some_and(|c| c.try_wait().is_ok_and(|o| o.is_some()))
                    });
                    if exited {
                        break;
                    }
                    continue;
                }
            };
            let text = String::from_utf8_lossy(&frag);
            let line = text.trim_end();
            if let Some(rest) = line.strip_prefix("__DL__|") {
                let parts: Vec<&str> = rest.split('|').collect();
                if parts.len() >= 6 {
                    ctx.patch(&id, |j| apply_progress(j, &parts));
                }
            } else if line.starts_with("__PP__|") {
                ctx.patch(&id, |j| j.status = JobStatus::Merging);
            }
        }
    }

    // Tiến trình con giữ stderr mở thì task này treo: quá hạn là huỷ, không chờ.
    if tokio::time::timeout(std::time::Duration::from_secs(2), stderr_task)
        .await
        .is_err()
    {
        // `timeout` đã huỷ future khi hết hạn — stderr_buf giữ phần đã đọc.
    }

    // Lấy exit code: lấy child ra khỏi map rồi chờ thật, tối đa 10 giây.
    let taken_child = ctx
        .children
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&id));
    let exit_ok = match taken_child {
        Some(mut child) => match tokio::time::timeout(
            std::time::Duration::from_secs(10),
            child.wait(),
        )
        .await
        {
            Ok(Ok(st)) => st.success(),
            Ok(Err(_)) => false,
            Err(_) => {
                if let Some(pid) = child.id() {
                    crate::proc::kill_tree_async(pid).await;
                }
                let _ = child.start_kill();
                false
            }
        },
        None => false,
    };

    if ctx.is_cancelled(&id) {
        ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
        remove_job_tmp(&tmp_dir, &mut resume_lock).await;
        return;
    }

    if !exit_ok {
        let stderr_text = stderr_buf.lock().map(|s| s.clone()).unwrap_or_default();
        let message = if stderr_text.trim().is_empty() {
            lang.strings().download_failed.to_string()
        } else if stderr_text.to_lowercase().contains("ffmpeg")
            && (stderr_text.to_lowercase().contains("not found")
                || stderr_text.to_lowercase().contains("not installed"))
        {
            lang.strings().ffmpeg_needed_merge_mp3.to_string()
        } else {
            friendly_error(&stderr_text, lang)
        };
        ctx.patch(&id, |j| {
            j.status = JobStatus::Error;
            j.error = Some(message);
        });
        // Giữ thư mục tạm: tải lại cùng URL/format/template sẽ resume từ
        // file `.part` dở dang thay vì tải lại từ đầu. Dọn ở lần tải thành
        // công kế tiếp hoặc khi quá cũ lúc khởi động.
        return;
    }

    let produced = match find_produced_files(&tmp_dir, mode, config.ffmpeg.is_some()).await {
        Produced::Files { media, extra } => (media, extra),
        Produced::OnlyFragments => {
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some(lang.strings().ffmpeg_missing_merge.to_string());
            });
            // Giữ mảnh đã tải: cài ffmpeg xong tải lại sẽ ghép tiếp, khỏi tải lại.
            return;
        }
        Produced::Empty => {
            let message = empty_result_message(&options);
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some(message);
            });
            remove_job_tmp(&tmp_dir, &mut resume_lock).await;
            return;
        }
    };

    let output_dir = config.output_dir;
    // Chuyển media trước, phụ đề sau: Done chỉ khi có ít nhất một file media
    // tới được thư mục lưu — phụ đề chuyển được một mình không thành kết quả,
    // và media còn trong thư mục tạm không bị dọn mất khi chuyển lỗi.
    // Lỗi một file: giữ file đã chuyển được và chuyển tiếp phần còn lại.
    let (media, extra) = produced;
    if let Err(e) = tokio::fs::create_dir_all(&output_dir).await {
        // File đã tải xong không được xoá vì lỗi thư mục lưu: đưa vào
        // recovered của gốc tạm (cleanup bỏ qua) và chỉ rõ đường dẫn trong lỗi.
        let kept = stash_recovered(&media.iter().chain(extra.iter()).cloned().collect::<Vec<_>>(), &recovered_dir, lang)
            .await
            .unwrap_or_else(|| tmp_dir.clone());
        ctx.patch(&id, |j| {
            j.status = JobStatus::Error;
            j.error = Some(lang.output_dir_create_failed_kept(e, kept.display()));
        });
        return;
    }
    let (moved_media, media_error) =
        match move_produced_files(&media, &tmp_dir, &output_dir, &title, lang, || ctx.is_cancelled(&id))
            .await
        {
            MoveProduced::Cancelled(moved) => {
                ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
                for done in &moved {
                    let _ = tokio::fs::remove_file(done).await;
                }
                remove_job_tmp(&tmp_dir, &mut resume_lock).await;
                return;
            }
            MoveProduced::Done {
                moved,
                first_error,
            } => (moved, first_error),
        };

    let Some(dest) = moved_media.first().cloned() else {
        // Chuyển file vào recovered để phiên sau không xoá mất, và ghi đường
        // dẫn vào lỗi — trước đây chỉ giữ ở tmp\<pid> rồi bị dọn lúc mở lại.
        let remaining = existing_files(&media).await;
        let kept = stash_recovered(&remaining, &recovered_dir, lang)
            .await
            .unwrap_or_else(|| tmp_dir.clone());
        let base =
            media_error.unwrap_or_else(|| lang.strings().result_not_found.to_string());
        ctx.patch(&id, |j| {
            j.status = JobStatus::Error;
            j.error = Some(lang.kept_at(base, kept.display()));
        });
        return;
    };

    let (moved_extra, extra_error) =
        match move_produced_files(&extra, &tmp_dir, &output_dir, &title, lang, || ctx.is_cancelled(&id))
            .await
        {
            MoveProduced::Cancelled(moved_extra) => {
                ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
                for done in moved_media.iter().chain(moved_extra.iter()) {
                    let _ = tokio::fs::remove_file(done).await;
                }
                remove_job_tmp(&tmp_dir, &mut resume_lock).await;
                return;
            }
            MoveProduced::Done {
                moved,
                first_error,
            } => (moved, first_error),
        };

    // File chuyển lỗi một phần (chapter/phụ đề) còn sót trong thư mục tạm:
    // đưa vào recovered trước khi dọn thư mục tạm ở dưới.
    let combined_error = match media_error.or(extra_error) {
        Some(error) => {
            let remaining = existing_files(
                &media.iter().chain(extra.iter()).cloned().collect::<Vec<_>>(),
            )
            .await;
            match stash_recovered(&remaining, &recovered_dir, lang).await {
                Some(kept) => Some(lang.error_kept_at(error, kept.display())),
                None => Some(error),
            }
        }
        None => None,
    };

    // Các bước trên có await (dọn file thừa, cất file lỗi): người dùng có thể
    // đã bấm Hủy trong lúc đó. Đặt Done đè lên sẽ làm nút Hủy trông như không
    // có tác dụng; hoàn lại file đã chuyển giống các nhánh hủy phía trên.
    if ctx.is_cancelled(&id) {
        ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
        for done in moved_media.iter().chain(moved_extra.iter()) {
            let _ = tokio::fs::remove_file(done).await;
        }
        remove_job_tmp(&tmp_dir, &mut resume_lock).await;
        return;
    }

    ctx.patch(&id, |j| {
        j.status = JobStatus::Done;
        j.percent = 100.0;
        j.filename = Some(dest.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
        j.path = Some(dest);
        // Lỗi ở file phụ (hoặc một chapter) không làm mất video, nhưng phải
        // có cảnh báo thay vì Done im lặng (giao diện đọc `error` của job
        // Done để hiện dòng này).
        j.error = combined_error;
    });

    remove_job_tmp(&tmp_dir, &mut resume_lock).await;
}

async fn existing_files(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for file in files {
        if tokio::fs::try_exists(file).await.unwrap_or(false) {
            out.push(file.clone());
        }
    }
    out
}

/// Tên thư mục tạm ổn định theo URL + format + template (+ container, codec,
/// khoảng tải, phụ đề và tham số bổ sung): tải lại sau lỗi tìm lại đúng thư
/// mục `.part` dở dang để resume, kể cả sang phiên app khác. Đổi phụ đề phải
/// ra thư mục khác, không thì file phụ đề cũ sót lại bị tính là kết quả lượt
/// mới. Hash FNV sẵn có (`thumb::stable_hash`) — chỉ là khoá thư mục, không
/// cần mật mã.
fn resume_key(
    url: &str,
    mode: FormatMode,
    format_id: Option<&str>,
    options: &Settings,
) -> String {
    let template = options
        .filename_template
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(DEFAULT_FILENAME_TEMPLATE);
    let section = Settings::trimmed(&options.download_sections).unwrap_or_default();
    // Định dạng âm thanh/chất lượng MP3 cũng vào khoá: đổi MP3→FLAC mà dùng lại
    // thư mục cũ thì file MP3 sót lại bị tính là kết quả của lượt FLAC.
    let mut key = format!(
        "{url}\u{1f}{mode:?}\u{1f}{}\u{1f}{template}\u{1f}{}\u{1f}{:?}\u{1f}{section}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{}\u{1f}{}",
        format_id.unwrap_or_default(),
        options.video_container.yt_dlp_format(),
        options.video_codec,
        options.audio_format,
        options.mp3_quality.audio_quality(),
        options.subtitle_separate,
        options.effective_subtitle_langs().unwrap_or_default(),
        Settings::trimmed(&options.convert_subs).unwrap_or_default(),
    );
    // Tuỳ chọn nhúng/cắt cũng đổi nội dung file kết quả: thiếu chúng thì lượt
    // thử lại dùng nhầm file đã xử lý của lượt trước cùng thư mục resume.
    key.push_str(&format!(
        "\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{:?}\u{1f}{}\u{1f}{}",
        options.embed_subtitles,
        options.subtitle_auto,
        options.embed_thumbnail,
        options.embed_metadata,
        options.embed_chapters,
        options.sponsorblock,
        Settings::trimmed(&options.sponsorblock_categories).unwrap_or_default(),
        options.split_chapters,
    ));
    key.push_str(&options.extra_args().join("\u{1f}"));
    // Tuỳ chọn chọn lọc nội dung cũng đổi kết quả hợp lệ của lượt tải.
    key.push_str(&format!(
        "\u{1f}{}\u{1f}{}\u{1f}{}",
        options.live_from_start,
        options.download_archive,
        Settings::trimmed(&options.match_filters).unwrap_or_default(),
    ));
    format!("resume-{:016x}", crate::thumb::stable_hash(&key))
}

/// Giữ thư mục resume của job này bằng file `.lock` không chia sẻ (Windows,
/// như `SessionLock`): CLI chạy song song với GUI (khoá phiên riêng) không
/// được ghi cùng một file `.part` với job của GUI. Mở thất bại vì tiến
/// trình khác đang giữ thì trả `None` để nơi gọi lùi sang thư mục theo pid.
fn lock_resume_dir(dir: &Path) -> Option<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0);
    }
    opts.open(dir.join(".lock")).ok()
}

/// Tạo thư mục tạm của job trong gốc tạm chính; hỏng thì lùi về gốc dự
/// phòng (kèm `recovered` của gốc đó) nếu có. Trả (thư mục tạm, recovered,
/// khoá thư mục). Tên thư mục là khoá resume ổn định (`resume_key`) nằm
/// thẳng dưới gốc tạm — không theo pid để phiên sau vẫn resume được; lúc
/// khởi động, thư mục này được miễn dọn phiên chết (xem
/// `clear_dead_sessions_in`). Thư mục bị tiến trình khác giữ khoá thì lùi
/// sang `{tên}-{pid}` như nhánh xung đột trong cùng tiến trình.
async fn prepare_job_tmp(
    primary_root: &Path,
    fallback_root: Option<&Path>,
    dir_name: &str,
) -> std::io::Result<(PathBuf, PathBuf, Option<std::fs::File>)> {
    let tmp_dir = primary_root.join(dir_name);
    let root = match tokio::fs::create_dir_all(&tmp_dir).await {
        Ok(()) => primary_root.to_path_buf(),
        Err(e) => {
            let Some(root) = fallback_root else {
                return Err(e);
            };
            tokio::fs::create_dir_all(root.join(dir_name)).await?;
            root.to_path_buf()
        }
    };
    let tmp_dir = root.join(dir_name);
    if let Some(lock) = lock_resume_dir(&tmp_dir) {
        return Ok((tmp_dir, root.join("recovered"), Some(lock)));
    }
    let alt = root.join(format!("{dir_name}-{}", std::process::id()));
    tokio::fs::create_dir_all(&alt).await?;
    let lock = lock_resume_dir(&alt);
    Ok((alt, root.join("recovered"), lock))
}

/// Xoá thư mục tạm của job: thả khoá thư mục trước để xoá được cả file
/// `.lock` (đang mở với share mode 0). Thư mục phiên/gốc không dọn ở đây:
/// thư mục phiên chứa `.lock` giữ cả phiên nên `remove_dir` không bao giờ
/// thành công lúc đang chạy — dọn ở `clear_dead_sessions_in` lúc khởi động.
async fn remove_job_tmp(tmp_dir: &Path, lock: &mut Option<std::fs::File>) {
    *lock = None;
    let _ = tokio::fs::remove_dir_all(tmp_dir).await;
}

/// Đổi tên các file chưa chuyển được vào `<gốc tạm>\recovered\` (rename cùng
/// ổ nên không chép lại hàng GB, kể cả khi ổ đầy). Trả đường dẫn file đầu
/// tiên đã giữ được; cleanup phiên sau bỏ qua thư mục này.
async fn stash_recovered(files: &[PathBuf], dir: &Path, lang: Lang) -> Option<PathBuf> {
    if files.is_empty() {
        return None;
    }
    tokio::fs::create_dir_all(dir).await.ok()?;
    let mut first = None;
    for file in files {
        let Some(name) = file.file_name() else { continue };
        // Giữ chỗ đích bằng create_new: hai job song song cất cùng tên không
        // được cùng nhận một đích rồi job sau đè mất job trước trong recovered.
        let name = name.to_string_lossy().to_string();
        let (stem, ext) = split_name(&name)
            .map(|(s, e)| (s, format!(".{e}")))
            .unwrap_or_else(|| (name.clone(), String::new()));
        let dest = match reserve_dest(dir, &stem, &ext, lang).await {
            Ok(d) => d,
            Err(_) => continue,
        };
        // Thử rename vài lần (file vừa tải có thể bị trình quét khoá thoáng
        // qua), rồi lùi về copy + xoá gốc — cũng cứu trường hợp khác ổ.
        let mut moved = false;
        for attempt in 0..3 {
            if tokio::fs::rename(file, &dest).await.is_ok() {
                moved = true;
                break;
            }
            if attempt < 2 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
        if !moved {
            match tokio::fs::copy(file, &dest).await {
                Ok(_) => {
                    let _ = tokio::fs::remove_file(file).await;
                    moved = true;
                }
                // Copy cụt bị bỏ lại chỉ rác thêm thư mục recovered không
                // bao giờ được dọn — xoá ngay phần vừa chép hỏng.
                Err(_) => {
                    let _ = tokio::fs::remove_file(&dest).await;
                }
            }
        }
        if moved {
            first.get_or_insert(dest);
        }
    }
    first
}

/// Kết quả tìm file sau khi tải xong.
#[derive(Debug)]
enum Produced {
    /// File kết quả cuối cùng (đã ghép nếu có) và các file phụ đề đi kèm.
    Files {
        /// File media (có thể nhiều file khi tách theo chapter).
        media: Vec<PathBuf>,
        /// File phụ đề rời đi cùng media.
        extra: Vec<PathBuf>,
    },
    /// Chỉ còn các file mảnh (video/âm thanh riêng) — cần ffmpeg để ghép.
    OnlyFragments,
    /// Không tìm thấy file nào.
    Empty,
}

const SUBTITLE_EXTENSIONS: [&str; 10] = [
    "srt", "vtt", "ass", "ssa", "lrc", "json3", "srv1", "srv2", "srv3", "ttml",
];

/// Mẫu tên file của người dùng có thể chứa thư mục con (ví dụ
/// `%(uploader)s/%(title)s.%(ext)s`) nên phải quét đệ quy — nếu không,
/// app sẽ báo "Tải xong nhưng không tìm thấy file kết quả".
async fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    const MAX_DEPTH: usize = 8;
    let mut queue: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
    while let Some((current, depth)) = queue.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        let Ok(mut entries) = tokio::fs::read_dir(&current).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            // file_type không theo symlink: junction trong thư mục tạm trỏ ra
            // ngoài sẽ bị bỏ qua thay vì kéo file ngoài vào kết quả rồi xoá.
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            if file_type.is_dir() {
                queue.push((path, depth + 1));
            } else if file_type.is_file() {
                out.push(path);
            }
        }
    }
}

/// Đọc một dòng hoặc tối đa 64 KB đầu của dòng: trang độc hại có thể phun
/// dữ liệu không newline dài hàng trăm MB, `read_until` sẽ phình theo.
/// Phần thừa của dòng dài được trả ở các lần gọi sau như "dòng" riêng —
/// nơi gọi chỉ giữ đuôi (stderr) hoặc bỏ qua dòng không khớp (stdout).
/// `pending` giữ phần đầu dòng dở dang qua các lần timeout ở stdout.
async fn next_line_or_cap<R>(reader: &mut R, pending: &mut Vec<u8>) -> Option<Vec<u8>>
where
    R: tokio::io::AsyncBufRead + Unpin,
{
    use tokio::io::AsyncBufReadExt;
    const MAX_LINE_BYTES: usize = 65_536;
    loop {
        if pending.len() >= MAX_LINE_BYTES {
            return Some(std::mem::take(pending));
        }
        let buf = match reader.fill_buf().await {
            Ok(buf) => buf,
            Err(_) => {
                return if pending.is_empty() {
                    None
                } else {
                    Some(std::mem::take(pending))
                }
            }
        };
        if buf.is_empty() {
            return if pending.is_empty() {
                None
            } else {
                Some(std::mem::take(pending))
            };
        }
        let room = MAX_LINE_BYTES - pending.len();
        let available = buf
            .iter()
            .position(|&b| b == b'\n')
            .map(|p| p + 1)
            .unwrap_or(buf.len());
        let take_n = room.min(available);
        pending.extend_from_slice(&buf[..take_n]);
        let done = (available <= buf.len() && take_n == available && buf[..available].ends_with(b"\n"))
            || pending.len() >= MAX_LINE_BYTES;
        reader.consume(take_n);
        if done {
            return Some(std::mem::take(pending));
        }
    }
}

async fn find_produced_files(dir: &Path, mode: FormatMode, has_ffmpeg: bool) -> Produced {
    let mut all: Vec<PathBuf> = Vec::new();
    collect_files(dir, &mut all).await;

    let media: Vec<PathBuf> = all
        .iter()
        .filter(|p| !is_fragment(p) && !is_subtitle(p) && !is_sidecar_file(p))
        .cloned()
        .collect();
    let subs: Vec<PathBuf> = all
        .iter()
        .filter(|p| is_subtitle(p))
        .cloned()
        .collect();
    if media.is_empty() {
        // `.part`/`.ytdl` là file dở dang, không phải kết quả: chỉ mảnh
        // `.f<digits>` mới vào nhánh cứu dưới đây.
        let format_frags: Vec<PathBuf> = all
            .iter()
            .filter(|p| is_format_fragment(p) && !is_subtitle(p))
            .cloned()
            .collect();
        if format_frags.is_empty() {
            return Produced::Empty;
        }
        // Một file duy nhất đuôi `.f<digits>` với mẫu tên tùy chỉnh (tiêu đề
        // kết thúc ".f1") là file kết quả đã ghép khi có ffmpeg — không phải
        // mảnh chưa ghép. Nhiều mảnh, hoặc thiếu ffmpeg, mới là chưa ghép.
        // Chỉ mảnh `.f<digits>` mới tính là chưa ghép: file `.part` sót lại
        // không được biến file đã ghép hợp lệ thành lỗi thiếu ffmpeg.
        if format_frags.len() > 1 || !has_ffmpeg {
            return Produced::OnlyFragments;
        }
        let mut media = format_frags;
        sort_by_preferred(&mut media, mode);
        let extra: Vec<PathBuf> = subs
            .into_iter()
            .filter(|sub| media.iter().any(|m| belongs_to(m, sub)))
            .collect();
        return Produced::Files { media, extra };
    }

    // Chỉ giữ lại phụ đề thuộc về một file media (bỏ phụ đề mồ côi). Ngoại
    // lệ: tách chapter thì phụ đề mang tên video gốc, không khớp tên từng
    // chapter — mọi phụ đề trong thư mục tạm của lượt này đều thuộc về nó.
    let extra: Vec<PathBuf> = if media.len() > 1 {
        subs
    } else {
        subs.into_iter()
            .filter(|sub| media.iter().any(|m| belongs_to(m, sub)))
            .collect()
    };

    let mut media = media;
    sort_by_preferred(&mut media, mode);

    Produced::Files { media, extra }
}

/// yt-dlp đặt tên phụ đề là "ten.vi.vtt" cho media "ten.mp4".
fn belongs_to(media: &Path, subtitle: &Path) -> bool {
    let (Some(m), Some(s)) = (media.file_stem(), subtitle.file_stem()) else {
        return false;
    };
    let m = m.to_string_lossy();
    let s = s.to_string_lossy();
    s == m || s.starts_with(&format!("{m}."))
}

/// Sắp xếp file media theo định dạng ưu tiên (file đầu tiên là chính),
/// rồi theo tên file: tách chương tạo nhiều file cùng đuôi, thứ tự quét
/// thư mục là ngẫu nhiên nên phải xếp tên để kết quả ổn định.
fn sort_by_preferred(files: &mut [PathBuf], mode: FormatMode) {
    let preferred: &[&str] = match mode {
        FormatMode::Audio => &["mp3", "m4a", "opus", "flac", "wav", "weba", "ogg"],
        FormatMode::Video => &["mp4", "mkv", "webm", "mov", "avi"],
    };
    let rank = |p: &Path| {
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        preferred
            .iter()
            .position(|want| *want == ext)
            .unwrap_or(preferred.len())
    };
    files.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.file_name().cmp(&b.file_name()))
    });
}

/// File phụ do yt-dlp ghi kèm (`--write-info-json`, `--write-thumbnail`):
/// không phải kết quả tải, đi vào thư mục lưu chỉ rác thêm mà còn có thể bị
/// tính là media khi lượt tải bị bỏ qua nhưng vẫn thoát 0.
fn is_sidecar_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // File khoá thư mục resume (xem `lock_resume_dir`) không phải kết quả.
    if name == ".lock" {
        return true;
    }
    if name.ends_with(".info.json") {
        return true;
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp")
}

fn is_subtitle(path: &Path) -> bool {
    path.extension()
        .map(|e| {
            let e = e.to_string_lossy().to_lowercase();
            SUBTITLE_EXTENSIONS.contains(&e.as_str())
        })
        .unwrap_or(false)
}

/// Kết quả chuyển hàng loạt file tải xong sang thư mục lưu.
#[derive(Debug)]
enum MoveProduced {
    Done {
        moved: Vec<PathBuf>,
        first_error: Option<String>,
    },
    Cancelled(Vec<PathBuf>),
}

/// Chuyển từng file; lỗi ở một file không dừng các file sau, lỗi đầu được
/// giữ lại để người gọi báo cho người dùng.
async fn move_produced_files(
    files: &[PathBuf],
    tmp_dir: &Path,
    output_dir: &Path,
    title: &str,
    lang: Lang,
    is_cancelled: impl Fn() -> bool,
) -> MoveProduced {
    let mut moved: Vec<PathBuf> = Vec::new();
    let mut first_error: Option<String> = None;
    for file in files {
        if is_cancelled() {
            return MoveProduced::Cancelled(moved);
        }
        match move_to_output(file, tmp_dir, output_dir, title, &is_cancelled, lang).await {
            Ok(dest) => moved.push(dest),
            Err(message) => {
                if is_cancelled() {
                    return MoveProduced::Cancelled(moved);
                }
                if first_error.is_none() {
                    first_error = Some(message);
                }
            }
        }
    }
    MoveProduced::Done {
        moved,
        first_error,
    }
}

/// Giữ chỗ một tên đích trống bằng `create_new` (kèm hậu tố " (1)", " (2)"…
/// khi trùng): hai job song song không thể cùng nhận một đích rồi job sau
/// ghi đè job trước. Trả về đường dẫn placeholder đã tạo.
async fn reserve_dest(dest_dir: &Path, stem: &str, ext: &str, lang: Lang) -> Result<PathBuf, String> {
    let mut n = 0u64;
    loop {
        let candidate = if n == 0 {
            dest_dir.join(format!("{stem}{ext}"))
        } else {
            dest_dir.join(format!("{stem} ({n}){ext}"))
        };
        n += 1;
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .await
        {
            Ok(handle) => {
                drop(handle);
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(lang.save_file_failed(e)),
        }
    }
}

/// Giữ nguyên cấu trúc thư mục con của mẫu tên file (ví dụ mẫu
/// `%(uploader)s/%(title)s.%(ext)s` sẽ tạo thư mục con theo tên uploader).
async fn move_to_output(
    file: &Path,
    tmp_dir: &Path,
    output_dir: &Path,
    title: &str,
    is_cancelled: impl Fn() -> bool,
    lang: Lang,
) -> Result<PathBuf, String> {
    // Ngoài thư mục tạm là file lạ (vd qua junction): không di chuyển thay vì
    // dùng đường dẫn tuyệt đối gốc làm đường dẫn tương đối.
    let rel = file
        .strip_prefix(tmp_dir)
        .map_err(|_| lang.file_outside_temp_dir())?;
    let parent = rel.parent().unwrap_or(Path::new(""));

    let mut dest_dir = output_dir.to_path_buf();
    for component in parent.components() {
        let name = component.as_os_str().to_string_lossy().to_string();
        let clean = paths::sanitize_filename_limit(&name, 60);
        if !clean.is_empty() {
            dest_dir = dest_dir.join(clean);
        }
    }
    if let Err(e) = tokio::fs::create_dir_all(&dest_dir).await {
        return Err(lang.create_output_dir_failed(e));
    }

    let file_name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    // Giữ đúng tên yt-dlp đã tạo (mẫu tên kèm `[id]` của video), chỉ làm sạch
    // ký tự không hợp lệ cho Windows. Giới hạn 150 ký tự để phần `[id]` ở
    // cuối không bị cắt mất.
    let clean_name = match split_name(&file_name) {
        Some((stem, ext)) => {
            let stem = paths::sanitize_filename_limit(&stem, 150);
            if stem.is_empty() {
                let fallback = paths::sanitize_filename(title);
                format!("{}.{ext}", if fallback.is_empty() { "video" } else { &fallback })
            } else {
                format!("{stem}.{ext}")
            }
        }
        None => {
            let name = paths::sanitize_filename_limit(&file_name, 150);
            if name.is_empty() {
                let fallback = paths::sanitize_filename(title);
                if fallback.is_empty() {
                    "video".to_string()
                } else {
                    fallback
                }
            } else {
                name
            }
        }
    };

    // Giữ chỗ đích bằng create_new (xem `reserve_dest`).
    let (stem, ext) = match split_name(&clean_name) {
        Some((s, e)) => (s, format!(".{e}")),
        None => (clean_name.clone(), String::new()),
    };
    let dest = reserve_dest(&dest_dir, &stem, &ext, lang).await?;
    if tokio::fs::rename(file, &dest).await.is_err() {
        return copy_to_output(file, dest, &dest_dir, &stem, &ext, &clean_name, is_cancelled, lang)
            .await;
    }
    Ok(dest)
}

/// Nhánh khác ổ đĩa của `move_to_output`: chép theo khối để hủy kiểm tra
/// được giữa chừng, vào file tạm cùng thư mục đích rồi mới rename vào tên cuối.
#[allow(clippy::too_many_arguments)]
async fn copy_to_output(
    file: &Path,
    dest: PathBuf,
    dest_dir: &Path,
    stem: &str,
    ext: &str,
    clean_name: &str,
    is_cancelled: impl Fn() -> bool,
    lang: Lang,
) -> Result<PathBuf, String> {
    // File vài GB không chép liền một mạch khi người dùng đã bấm Hủy.
    // Tên tạm lấy từ đích đã giữ chỗ (đã gồm hậu tố " (1)" nếu trùng):
    // hai job song song không thể cùng chọn một file tạm như khi dùng
    // clean_name trần — unique_path chỉ kiểm tra-exists chứ không giữ chỗ.
    let dest_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| clean_name.to_string());
    let seq = COPY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_dest = paths::unique_path(
        dest_dir,
        &format!("{dest_name}.part-{}-{seq}", std::process::id()),
    );
    // Xoá placeholder tên cuối trước khi chép dài: trong lúc chép (vài
    // phút với file lớn khác ổ) thư mục lưu không hiện file 0 byte mang
    // tên cuối, và tắt app giữa chừng không để lại file rỗng đó. Tên
    // cuối được giữ chỗ lại ngay trước rename cuối bên dưới.
    let _ = tokio::fs::remove_file(&dest).await;
    let copied = async {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut src = tokio::fs::File::open(file).await?;
        let mut dst = tokio::fs::File::create(&tmp_dest).await?;
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            if is_cancelled() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    lang.strings().cancelled,
                ));
            }
            let n = src.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n]).await?;
        }
        dst.flush().await?;
        Ok::<(), std::io::Error>(())
    }
    .await;
    if let Err(e) = copied {
        // Placeholder tên cuối đã xoá trước khi chép — không đụng nữa
        // (job khác có thể đã lấy tên đó trong lúc chép).
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        return Err(lang.save_file_failed(e));
    }
    // Chép xong: giữ chỗ tên cuối lần nữa (có thể thêm hậu tố nếu job
    // khác đã lấy tên trong lúc chép) rồi rename đè placeholder.
    // Lỗi ở đây phải dọn file tạm đã chép xong, không để sót `.part-*`.
    let dest = match reserve_dest(dest_dir, stem, ext, lang).await {
        Ok(d) => d,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp_dest).await;
            return Err(e);
        }
    };
    if tokio::fs::rename(&tmp_dest, &dest).await.is_err() {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        let _ = tokio::fs::remove_file(&dest).await;
        return Err(lang.strings().save_file_temp_replace_failed.to_string());
    }
    let _ = tokio::fs::remove_file(file).await;
    Ok(dest)
}

/// Mẫu tên file chỉ được tạo thư mục con tương đối trong thư mục tạm:
/// bỏ mọi thành phần `..`, gốc và tiền tố ổ đĩa — nếu không file ghi ra
/// ngoài thư mục quét kết quả, job báo lỗi và file mồ côi bị dọn mất.
fn sanitize_template_path(template: &str) -> String {
    use std::path::Component;
    let parts: Vec<String> = Path::new(template)
        .components()
        .filter_map(|c| match c {
            Component::Normal(os) => {
                // Windows cắt dấu chấm/khoảng trắng cuối mỗi phần đường dẫn:
                // ".. " và "..." phải bị loại như "..", không giữ nguyên.
                let trimmed = os.to_string_lossy();
                let trimmed = trimmed.trim_end_matches(['.', ' ']);
                if trimmed.is_empty() || trimmed == ".." {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            }
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        DEFAULT_FILENAME_TEMPLATE.to_string()
    } else {
        parts.join("/")
    }
}

/// File trung gian của yt-dlp không phải kết quả cuối.
///
/// yt-dlp đặt tên file mảnh theo dạng "ten.f140.mp4" (YouTube) hoặc
/// "ten.f1600692025428656v.mp4" (Facebook, id có chữ cái ở cuối).
/// File đang tải dở có đuôi ".part" và file trạng thái có đuôi ".ytdl".
fn is_fragment(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    ext == "part" || ext == "ytdl" || ext == "temp" || is_format_fragment(path)
}

/// Chỉ các mảnh `.f<digits>` chưa ghép — phân biệt với `.part` dở dang ở
/// nhánh cứu file kết quả trong `find_produced_files`.
fn is_format_fragment(path: &Path) -> bool {
    // Chỉ segment cuối trước đuôi file mới là mã mảnh ("ten.f140.mp4").
    // Đoạn giữa tên như "show.f140.live [id].mp4" là file kết quả hợp lệ.
    path.file_stem()
        .and_then(|s| s.to_string_lossy().rsplit_once('.').map(|(_, last)| last.to_string()))
        .map(|part| {
            let Some(rest) = part.strip_prefix('f') else {
                return false;
            };
            if rest.is_empty() {
                return false;
            }
            // "f140" hoặc "f1600692025428656v": phần số, có thể thêm chữ cái cuối.
            let digits = match rest.strip_suffix(|c: char| c.is_ascii_alphabetic()) {
                Some(d) => d,
                None => rest,
            };
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        })
        .unwrap_or(false)
}

/// Video tải gồm hai luồng nối tiếp (video rồi âm thanh), mỗi luồng đếm
/// byte riêng. Số byte tụt xuống nghĩa là yt-dlp đã chuyển sang luồng mới.
fn apply_progress(job: &mut Job, parts: &[&str]) {
    if parts.len() < 6 {
        return;
    }
    let downloaded = parse_u64(parts[1]);
    let total = parse_u64(parts[2]).or_else(|| parse_u64(parts[3]));
    let speed = parse_f64(parts[4]);
    let eta = parse_u64(parts[5]);

    if parts[0] == "finished" {
        job.stream_finished = true;
    }

    // Chuyển luồng khi luồng trước đã xong hẳn: báo `finished` hoặc chạm tổng.
    // Byte tụt giữa chừng mà luồng chưa xong là yt-dlp đang thử tải lại, không
    // phải luồng mới — kể cả khi không rõ tổng dung lượng (stream_total == 0):
    // lấy đó làm dấu chuyển luồng sẽ cộng trùng byte đã tải dở vào done_bytes.
    // `total_bytes_estimate` có thể lớn thừa (950 < 1000) nên không chỉ dựa
    // vào chạm tổng.
    let new_stream = match downloaded {
        Some(d) => {
            d < job.stream_downloaded
                && job.stream_downloaded > 0
                && (job.stream_finished
                    || (job.stream_total > 0 && job.stream_downloaded >= job.stream_total))
        }
        None => false,
    };
    if new_stream {
        job.done_bytes = job.done_bytes.saturating_add(job.stream_downloaded);
        job.done_total = job.done_total.saturating_add(job.stream_total);
        job.stream_index = job.stream_index.saturating_add(1);
        job.stream_downloaded = 0;
        job.stream_total = 0;
        job.stream_finished = false;
    }

    if let Some(d) = downloaded {
        job.stream_downloaded = d;
    }
    if let Some(t) = total {
        job.stream_total = t;
    }
    if let Some(s) = speed {
        job.speed = s;
    }
    if let Some(e) = eta {
        job.eta = e;
    }

    job.downloaded = job.done_bytes.saturating_add(job.stream_downloaded);
    job.total = job.done_total.saturating_add(job.stream_total);
    if job.total > 0 {
        job.percent =
            ((job.downloaded as f64 / job.total as f64) * 100.0).clamp(0.0, 100.0) as f32;
    }
}

/// Giữ tối đa ~64 KB cuối của stderr. Điểm cắt phải nằm ở biên ký tự:
/// cắt giữa ký tự UTF-8 nhiều byte làm `drain` panic, reader chết, pipe đầy.
/// Ngưỡng cắt (256 KB) cao hơn nhiều mức giữ: dưới ngưỡng không `drain` mỗi dòng.
fn trim_stderr_front(buf: &mut String) {
    if buf.len() <= 256_000 {
        return;
    }
    let mut cut = buf.len() - 32_000;
    while cut < buf.len() && !buf.is_char_boundary(cut) {
        cut += 1;
    }
    buf.drain(..cut);
}

fn parse_u64(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("NA") || t.eq_ignore_ascii_case("None") {
        return None;
    }
    t.parse::<f64>().ok().map(|v| v as u64)
}

fn parse_f64(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("NA") || t.eq_ignore_ascii_case("None") {
        return None;
    }
    t.parse::<f64>().ok()
}

fn new_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let rand: u64 = {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let mut h = RandomState::new().build_hasher();
        h.write_u64(nanos as u64);
        h.finish()
    };
    format!("{:x}{:x}{:x}", nanos as u64, pid, rand)
}

/// Sao chép file sang vị trí khác (dùng cho chức năng "Lưu thành…").
pub fn copy_to(source: &Path, dest: &Path, lang: Lang) -> Result<()> {
    // Dialog gợi ý sẵn đúng thư mục + tên file: dest == src phải bị chặn tường
    // minh thay vì trông chờ fs::copy tự tránh truncate file nguồn.
    let same = source == dest
        || matches!(
            (source.canonicalize(), dest.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        );
    if same {
        anyhow::bail!("{}", lang.strings().dest_same_as_source);
    }
    // Chép vào file tạm cùng thư mục đích rồi rename thay thế: chép hỏng
    // giữa chừng (đĩa đầy...) không phá file cũ ở đích.
    let file_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "video".to_string());
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let seq = COPY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = paths::unique_path(
        parent,
        &format!("{file_name}.part-{}-{seq}", std::process::id()),
    );
    if let Err(e) = std::fs::copy(source, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        anyhow::bail!("{}", lang.save_file_failed(e));
    }
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        anyhow::anyhow!("{}", lang.save_file_failed(e))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{AudioFormat, VideoCodec, VideoContainer};

    fn job(mode: FormatMode) -> Job {
        Job {
            id: "j1".into(),
            url: "https://example.com".into(),
            title: "t".into(),
            mode,
            format_id: None,
            options: Settings { language: Lang::Vi, ..Default::default() },
            status: JobStatus::Downloading,
            percent: 0.0,
            downloaded: 0,
            total: 0,
            speed: 0.0,
            eta: 0,
            error: None,
            filename: None,
            path: None,
            stream_index: 0,
            stream_downloaded: 0,
            stream_total: 0,
            done_bytes: 0,
            done_total: 0,
            stream_finished: false,
        }
    }

    fn progress(
        status: &'static str,
        done: &'static str,
        total: &'static str,
        speed: &'static str,
        eta: &'static str,
    ) -> Vec<&'static str> {
        vec![status, done, total, "NA", speed, eta]
    }

    #[test]
    fn default_template_caps_title_and_adds_id() {
        assert_eq!(DEFAULT_FILENAME_TEMPLATE, "%(title).100B [%(id)s].%(ext)s");
    }

    #[test]
    fn version_numbers_keep_digits_after_letter_prefixes() {
        assert_eq!(version_numbers("2025.11.12"), [2025, 11, 12]);
        assert_eq!(version_numbers("N-129635-g3d9c1e0"), [129635, 3, 9, 1, 0]);
        assert_eq!(version_numbers("N129635"), [129635]);
        assert_eq!(version_numbers("v2.9.8"), [2, 9, 8]);
        assert_eq!(version_numbers("7.1.1 (essentials)"), [7, 1, 1]);
        assert!(version_numbers("N").is_empty());
        assert!(version_numbers("").is_empty());
        // Nhóm số tràn u64 vẫn được giữ (ở mức tối đa) thay vì biến mất.
        assert_eq!(version_numbers("99999999999999999999999999"), [u64::MAX]);
    }

    #[test]
    fn fragment_files_are_recognized() {
        // YouTube: "ten.f140.mp4"
        assert!(is_fragment(Path::new("ten.f140.mp4")));
        // Facebook: id có chữ cái ở cuối.
        assert!(is_fragment(Path::new(
            "3.1M views _ GTA 6.f1600692025428656v.mp4"
        )));
        // File kết quả cuối cùng không phải mảnh.
        assert!(!is_fragment(Path::new(
            "3.1M views _ GTA 6 [2333040114038920].mp4"
        )));
        assert!(!is_fragment(Path::new("video.mp4")));
        // Đoạn f<digits> ở giữa tên không phải mảnh — đây là file kết quả.
        assert!(!is_fragment(Path::new("show.f140.live [123].mp4")));
        // Không có dấu chấm trước mã → không phải mảnh.
        assert!(!is_fragment(Path::new("f140.mp4")));
    }

    #[test]
    fn stderr_trim_keeps_char_boundary() {
        // Ngưỡng cắt mới cao (256KB): dưới ngưỡng thì không drain mỗi dòng.
        let mut below = "a".repeat(100_000);
        trim_stderr_front(&mut below);
        assert_eq!(below.len(), 100_000);

        let mut buf = "é".repeat(150_000); // 300_000 byte, cắt nửa ký tự nếu không cẩn thận
        trim_stderr_front(&mut buf);
        assert!(buf.len() <= 64_000, "{}", buf.len());
        assert!(buf.is_char_boundary(buf.len()));
        assert!(buf.chars().all(|c| c == 'é'));
    }

    #[tokio::test]
    async fn produced_file_ignores_fragments() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-produced-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Chỉ có file mảnh → cần ffmpeg để ghép.
        std::fs::write(dir.join("video.f1600692025428656v.mp4"), b"x").unwrap();
        assert!(matches!(
            find_produced_files(&dir, FormatMode::Video, false).await,
            Produced::OnlyFragments
        ));

        // Một file duy nhất đuôi .f<digits> (tiêu đề "Highlights.f1") với
        // ffmpeg đã cấu hình là kết quả đã ghép, không phải mảnh chưa ghép.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Highlights.f1.mp4"), b"x").unwrap();
        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, .. } => {
                assert!(media[0].ends_with("Highlights.f1.mp4"))
            }
            other => panic!("kỳ vọng file kết quả, có {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("video.f1600692025428656v.mp4"), b"x").unwrap();

        // Có file ghép → dùng file đó.
        std::fs::write(dir.join("video [123].mp4"), b"y").unwrap();
        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, .. } => assert!(media[0].ends_with("video [123].mp4")),
            other => panic!("kỳ vọng file kết quả, có {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn single_fragment_keeps_subtitles_and_ignores_part_leftovers() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-singlefrag-subs-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Highlights.f1.mp4"), b"x").unwrap();
        std::fs::write(dir.join("Highlights.f1.vi.vtt"), b"s").unwrap();
        std::fs::write(dir.join("clip.mp4.part"), b"p").unwrap();
        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, extra } => {
                assert!(media.iter().any(|m| m.ends_with("Highlights.f1.mp4")));
                assert!(
                    extra.iter().any(|s| s.ends_with("Highlights.f1.vi.vtt")),
                    "phụ đề phải đi kèm, extra: {extra:?}"
                );
            }
            other => panic!("kỳ vọng file kết quả, có {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn collect_files_skips_symlinked_dir() {
        let root = std::env::temp_dir().join("rust-yt-dlp-gui-collect-link-test");
        let _ = std::fs::remove_dir_all(&root);
        let outside = root.join("outside");
        let tmp = root.join("tmp");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(outside.join("secret.mp4"), b"x").unwrap();
        std::fs::write(tmp.join("real.mp4"), b"x").unwrap();
        // Junction không cần quyền admin như symlink.
        let linked = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(tmp.join("link"))
            .arg(&outside)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !linked {
            let _ = std::fs::remove_dir_all(&root);
            return;
        }
        let mut out = Vec::new();
        collect_files(&tmp, &mut out).await;
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].ends_with("real.mp4"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn capped_line_reader_bounds_long_line_and_keeps_next_line() {
        use tokio::io::BufReader;
        let mut data = vec![b'a'; 200_000];
        data.push(b'\n');
        data.extend_from_slice(b"next\n");
        let mut reader = BufReader::new(std::io::Cursor::new(data.clone()));
        let mut pending: Vec<u8> = Vec::new();
        let mut joined: Vec<u8> = Vec::new();
        loop {
            let Some(frag) = next_line_or_cap(&mut reader, &mut pending).await else {
                break;
            };
            assert!(frag.len() <= 65_536, "fragment phình {} byte", frag.len());
            joined.extend_from_slice(&frag);
            if joined.ends_with(b"next\n") {
                break;
            }
        }
        assert_eq!(joined, data);
    }

    #[tokio::test]
    async fn produced_ttml_subtitle_alone_is_not_media() {
        // yt-dlp cũng ghi phụ đề `.ttml`/`.srv1`/`.srv2`: nếu tính là media,
        // lượt tải thiếu ffmpeg (chỉ còn mảnh + phụ đề) sẽ báo Done sai.
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-ttml-subs-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("video.f1600692025428656v.mp4"), b"x").unwrap();
        for ext in ["ttml", "srv1", "srv2"] {
            assert!(is_subtitle(&dir.join(format!("subs.en.{ext}"))), "{ext}");
        }
        std::fs::write(dir.join("subs.en.ttml"), b"s").unwrap();
        assert!(matches!(
            find_produced_files(&dir, FormatMode::Video, false).await,
            Produced::OnlyFragments
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn produced_sidecar_files_are_not_media() {
        // `--write-info-json`/`--write-thumbnail` để lại `.info.json`/`.jpg`
        // trong thư mục tạm: không được tính là kết quả (lượt bị archive bỏ
        // qua nhưng thoát 0 chỉ còn sidecar sẽ báo Done sai), cũng không
        // được chuyển vào thư mục lưu cùng video thật.
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-sidecar-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("video.info.json"), b"{}").unwrap();
        std::fs::write(dir.join("video.jpg"), b"x").unwrap();
        assert!(matches!(
            find_produced_files(&dir, FormatMode::Video, true).await,
            Produced::Empty
        ));
        std::fs::write(dir.join("video.mp4"), b"y").unwrap();
        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, .. } => assert_eq!(media.len(), 1),
            other => panic!("kỳ vọng một file media, có {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn produced_part_file_alone_is_not_a_finished_download() {
        // Chỉ còn file đang tải dở (.part) là chưa xong — không được báo
        // Done và chuyển file dở dang vào thư mục lưu.
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-part-only-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("video.mp4.part"), b"x").unwrap();
        assert!(
            matches!(
                find_produced_files(&dir, FormatMode::Video, true).await,
                Produced::Empty
            ),
            "file .part đơn độc phải là Empty, không phải một lượt tải xong"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Mẫu tên file có thư mục con → file tải xong nằm sâu hơn một cấp.
    #[tokio::test]
    async fn produced_file_is_found_in_subdirectory() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-subdir-test");
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("Uploader Name");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("video [123].mp4"), b"z").unwrap();

        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, .. } => {
                assert_eq!(media.len(), 1);
                assert!(media[0].ends_with("video [123].mp4"));
                assert!(media[0].parent().unwrap().ends_with("Uploader Name"));
            }
            other => panic!("kỳ vọng tìm thấy file trong thư mục con, có {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// File phụ đề đi kèm phải được chuyển sang cùng video.
    #[tokio::test]
    async fn produced_files_include_matching_subtitles() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-subs-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("video [123].mp4"), b"m").unwrap();
        std::fs::write(dir.join("video [123].vi.vtt"), b"s").unwrap();
        std::fs::write(dir.join("khac.vi.vtt"), b"s").unwrap();

        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, extra } => {
                assert_eq!(media.len(), 1);
                assert_eq!(extra.len(), 1, "chỉ giữ phụ đề thuộc về video");
                assert!(extra[0].ends_with("video [123].vi.vtt"));
            }
            other => panic!("kỳ vọng có file kết quả, có {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Tách theo chapter: file phụ đề mang tên video gốc (không khớp tên
    /// từng chapter) nhưng vẫn thuộc lượt tải này — không được bỏ mất.
    #[tokio::test]
    async fn produced_split_chapter_subtitles_are_kept() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-chapter-subs-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("video - 001 - Mo dau.mp4"), b"m").unwrap();
        std::fs::write(dir.join("video - 002 - Ket.mp4"), b"m").unwrap();
        std::fs::write(dir.join("video.vi.vtt"), b"s").unwrap();

        match find_produced_files(&dir, FormatMode::Video, true).await {
            Produced::Files { media, extra } => {
                assert_eq!(media.len(), 2, "{media:?}");
                assert_eq!(extra.len(), 1, "{extra:?}");
                assert!(extra[0].ends_with("video.vi.vtt"));
            }
            other => panic!("kỳ vọng có file kết quả, có {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn split_chapters_sort_by_name_within_same_extension() {
        // Thứ tự quét thư mục là ngẫu nhiên: các chương cùng đuôi .mp4 phải
        // ra theo tên, nếu không thẻ hiện chương bất kỳ làm file kết quả.
        let mut files = vec![
            PathBuf::from("video - 002 - Ket.mp4"),
            PathBuf::from("video - 001 - Mo dau.mp4"),
            PathBuf::from("video - 003 - Cuoi.mp4"),
            PathBuf::from("video - 001 - Mo dau.mkv"),
        ];
        sort_by_preferred(&mut files, FormatMode::Video);
        assert_eq!(files[0].file_name().unwrap(), "video - 001 - Mo dau.mp4");
        assert_eq!(files[1].file_name().unwrap(), "video - 002 - Ket.mp4");
        assert_eq!(files[2].file_name().unwrap(), "video - 003 - Cuoi.mp4");
        // Ưu tiên đuôi vẫn thắng tên: .mkv sau mọi .mp4.
        assert_eq!(files[3].extension().unwrap(), "mkv");
    }

    #[tokio::test]
    async fn stash_recovered_moves_file_out_of_session_tmp() {
        // File chuyển vào thư mục lưu thất bại phải nằm ở recovered —
        // nơi clear_dead_sessions_for bỏ qua — thay vì chết ở tmp\<pid>.
        // Nguồn và đích cùng một cây temp riêng của test: không dùng thư
        // mục recovered thật (chung với test song song) và không đổi ổ.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-stash-{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let src_dir = root.join("session/job");
        let dest_dir = root.join("recovered");
        tokio::fs::create_dir_all(&src_dir).await.unwrap();
        let src = src_dir.join("video [x].mp4");
        tokio::fs::write(&src, b"data").await.unwrap();

        let kept = stash_recovered(std::slice::from_ref(&src), &dest_dir, Lang::Vi)
            .await
            .expect("phải giữ được file");

        assert!(kept.starts_with(&dest_dir), "{kept:?}");
        assert_eq!(tokio::fs::read(&kept).await.unwrap(), b"data");
        assert!(!src.exists(), "file gốc phải đã chuyển đi");
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    /// Hai job song song cất cùng một tên file: cả hai file gốc phải còn
    /// nguyên trong recovered (tên khác nhau), không đè mất nhau.
    #[tokio::test]
    async fn stash_recovered_parallel_same_name_keeps_both() {
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-stash-par-{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let dest_dir = root.join("recovered");
        let mut srcs = Vec::new();
        for (job, data) in [("job1", b"mot".as_slice()), ("job2", b"hai".as_slice())] {
            let dir = root.join(job);
            tokio::fs::create_dir_all(&dir).await.unwrap();
            let src = dir.join("video.mp4");
            tokio::fs::write(&src, data).await.unwrap();
            srcs.push(src);
        }
        let (a, b) = tokio::join!(
            stash_recovered(std::slice::from_ref(&srcs[0]), &dest_dir, Lang::Vi),
            stash_recovered(std::slice::from_ref(&srcs[1]), &dest_dir, Lang::Vi),
        );
        let kept_a = a.expect("job1 phải giữ được file");
        let kept_b = b.expect("job2 phải giữ được file");
        assert_ne!(kept_a, kept_b, "hai job không được nhận cùng một đích");
        let mut contents = vec![
            tokio::fs::read(&kept_a).await.unwrap(),
            tokio::fs::read(&kept_b).await.unwrap(),
        ];
        contents.sort();
        assert_eq!(contents, vec![b"hai".to_vec(), b"mot".to_vec()]);
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn prepare_job_tmp_prefers_primary_root() {
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-jobtmp-{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let primary = root.join("primary");
        let fallback = root.join("fallback");
        let (tmp_dir, recovered, _lock) = prepare_job_tmp(&primary, Some(&fallback), "job1")
            .await
            .unwrap();
        assert_eq!(tmp_dir, primary.join("job1"));
        assert!(tmp_dir.is_dir());
        assert_eq!(recovered, primary.join("recovered"));
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn prepare_job_tmp_falls_back_when_primary_blocked() {
        // Thư mục lưu chỉ-đọc: đường pid trong gốc tạm là file thường nên
        // tạo thư mục hỏng — phải lùi về gốc dự phòng cạnh exe như trước.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-jobtmp-fallback-{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let primary = root.join("primary");
        tokio::fs::create_dir_all(&primary).await.unwrap();
        tokio::fs::write(primary.join("job1"), b"x").await.unwrap();
        let fallback = root.join("fallback");
        let (tmp_dir, recovered, _lock) = prepare_job_tmp(&primary, Some(&fallback), "job1")
            .await
            .unwrap();
        assert_eq!(tmp_dir, fallback.join("job1"));
        assert!(tmp_dir.is_dir());
        assert_eq!(recovered, fallback.join("recovered"));
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn remove_job_tmp_removes_only_job_dir() {
        // Thư mục phiên thật chứa `.lock` giữ cả phiên và `recovered` nằm
        // ở gốc: dọn job chỉ được xoá thư mục của job, giữ nguyên hai thứ đó.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-jobtmp-keep-{}",
            std::process::id()
        ));
        let _ = tokio::fs::remove_dir_all(&root).await;
        let primary = root.join("primary");
        let (tmp_dir, recovered, mut lock) = prepare_job_tmp(&primary, None, "job1").await.unwrap();
        tokio::fs::create_dir_all(&recovered).await.unwrap();
        tokio::fs::write(recovered.join("keep.mp4"), b"x").await.unwrap();
        tokio::fs::write(tmp_dir.parent().unwrap().join(".lock"), b"x")
            .await
            .unwrap();
        tokio::fs::write(tmp_dir.join("video.mp4"), b"x").await.unwrap();

        remove_job_tmp(&tmp_dir, &mut lock).await;

        assert!(!tmp_dir.exists());
        assert!(tmp_dir.parent().unwrap().join(".lock").is_file());
        assert!(recovered.join("keep.mp4").is_file());
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    // Khoá thư mục resume: tiến trình thứ hai (CLI khi GUI đang chạy) không
    // mở được `.lock` đang giữ nên phải lùi sang thư mục theo pid.
    #[cfg(windows)]
    #[test]
    fn resume_dir_lock_blocks_second_open() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-resume-lock-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = lock_resume_dir(&dir).expect("lần mở đầu giữ được khoá");
        assert!(lock_resume_dir(&dir).is_none(), "tiến trình khác phải bị chặn");
        drop(first);
        assert!(lock_resume_dir(&dir).is_some(), "thả khoá thì mở lại được");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_path_cannot_escape_tmp_dir() {
        assert_eq!(
            sanitize_template_path("../%(title)s.%(ext)s"),
            "%(title)s.%(ext)s"
        );
        assert_eq!(
            sanitize_template_path("%(uploader)s/%(title)s.%(ext)s"),
            "%(uploader)s/%(title)s.%(ext)s"
        );
        assert_eq!(sanitize_template_path(".."), DEFAULT_FILENAME_TEMPLATE);
        assert_eq!(sanitize_template_path(""), DEFAULT_FILENAME_TEMPLATE);
        // Windows cắt dấu chấm/khoảng trắng cuối phần đường dẫn nên các
        // dạng này cũng là ".." / thư mục hiện tại khi ghi file thật.
        assert_eq!(
            sanitize_template_path(".. /%(title)s.%(ext)s"),
            "%(title)s.%(ext)s"
        );
        assert_eq!(
            sanitize_template_path(".../%(title)s.%(ext)s"),
            "%(title)s.%(ext)s"
        );
        if cfg!(windows) {
            assert_eq!(
                sanitize_template_path(r"C:\evil\%(title)s.%(ext)s"),
                "evil/%(title)s.%(ext)s"
            );
        }
    }

    #[test]
    fn split_name_splits_extension() {
        assert_eq!(
            split_name("video [123].mp4"),
            Some(("video [123]".to_string(), "mp4".to_string()))
        );
        assert_eq!(split_name("video"), None);
    }

    /// Mẫu tên file có thư mục con → thư mục con được giữ lại khi chuyển file.
    #[tokio::test]
    async fn move_to_output_keeps_subdirectory() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-move-test");
        let _ = std::fs::remove_dir_all(&base);
        let tmp_dir = base.join("tmp");
        let out_dir = base.join("out");
        let sub = tmp_dir.join("Uploader Name");
        std::fs::create_dir_all(&sub).unwrap();

        let source = sub.join("video [123].mp4");
        std::fs::write(&source, b"x").unwrap();

        let dest = move_to_output(&source, &tmp_dir, &out_dir, "Tiêu đề", || false, Lang::Vi)
            .await
            .expect("phải chuyển được file");

        assert!(dest.starts_with(&out_dir), "{dest:?}");
        assert!(
            dest.parent()
                .unwrap()
                .ends_with("Uploader Name"),
            "{dest:?}"
        );
        assert!(dest.ends_with("video [123].mp4"), "{dest:?}");
        assert!(dest.is_file());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn js_runtimes_flag_needs_recent_ytdlp() {
        assert!(version_at_least(Some("2025.11.12"), JS_RUNTIMES_MIN_VERSION));
        assert!(version_at_least(Some("2026.11.23"), JS_RUNTIMES_MIN_VERSION));
        assert!(!version_at_least(Some("2025.10.09"), JS_RUNTIMES_MIN_VERSION));
        // Không rõ phiên bản → bỏ qua cờ mới cho an toàn.
        assert!(!version_at_least(None, JS_RUNTIMES_MIN_VERSION));
    }

    #[test]
    fn download_options_build_expected_arguments() {
        let options = Settings {
            audio_format: AudioFormat::M4a,
            embed_subtitles: true,
            subtitle_auto: true,
            subtitle_langs: Some("vi,en.*".into()),
            embed_metadata: true,
            embed_chapters: true,
            sponsorblock: SponsorBlockMode::Remove,
            split_chapters: true,
            download_sections: Some("*01:20-03:45".into()),
            concurrent_fragments: 4,
            download_archive: true,
            ..Default::default()
        };

        let args = options.build_args(FormatMode::Audio, None, None);

        assert!(args.windows(2).any(|w| w == ["-x", "--audio-format"]), "{args:?}");
        assert!(args.iter().any(|a| a == "m4a"), "{args:?}");
        assert!(args.iter().any(|a| a == "--embed-subs"), "{args:?}");
        assert!(args.iter().any(|a| a == "--write-auto-subs"), "{args:?}");
        assert!(args.iter().any(|a| a == "vi,en.*"), "{args:?}");
        assert!(args.iter().any(|a| a == "--embed-metadata"), "{args:?}");
        assert!(args.iter().any(|a| a == "--embed-chapters"), "{args:?}");
        assert!(args.iter().any(|a| a == "--sponsorblock-remove"), "{args:?}");
        assert!(args.iter().any(|a| a == "--split-chapters"), "{args:?}");
        assert!(args.iter().any(|a| a == "--download-sections"), "{args:?}");
        assert!(args.iter().any(|a| a == "--force-keyframes-at-cuts"), "{args:?}");
        assert!(args.iter().any(|a| a == "-N"), "{args:?}");
        assert!(args.iter().any(|a| a == "--download-archive"), "{args:?}");
        // Chưa bật JS runtime nên không có --js-runtimes.
        assert!(!args.iter().any(|a| a == "--js-runtimes"), "{args:?}");
    }

    #[test]
    fn video_format_selector_groups_chosen_format_with_audio() {
        let options = Settings::default();
        let args = options.build_args(FormatMode::Video, Some("137"), None);
        assert!(args.iter().any(|a| a == "(137+bestaudio)/137"), "{args:?}");
        let options = Settings {
            video_codec: VideoCodec::Compatible,
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, Some("137"), None);
        assert!(
            args.iter()
                .any(|a| a == "(137+bestaudio[acodec^=mp4a]/bestaudio)/137"),
            "{args:?}"
        );
    }

    #[test]
    fn unsafe_format_id_falls_back_to_best_selector() {
        // Id chứa cú pháp selector của yt-dlp (`/`) không được ghép thô.
        let options = Settings::default();
        let args = options.build_args(FormatMode::Video, Some("137/best"), None);
        assert!(
            args.iter().any(|a| a == "bestvideo+bestaudio/best"),
            "{args:?}"
        );
        assert!(!args.iter().any(|a| a.contains("137")), "{args:?}");
    }

    #[test]
    fn settings_rate_limit_is_normalized_in_build_args() {
        // Job lưu thẳng Settings thô: chuẩn hoá "2" → "2M" xảy ra ở build_args
        // thay vì mapper như trước.
        let s = Settings {
            rate_limit: Some("2".into()),
            ..Default::default()
        };
        let args = s.build_args(FormatMode::Video, None, None);
        assert!(
            args.windows(2).any(|w| w == ["--limit-rate", "2M"]),
            "{args:?}"
        );
    }

    #[test]
    fn empty_result_explains_archive_and_filter_skips() {
        let arch = Settings {
            download_archive: true,
            language: Lang::Vi,
            ..Default::default()
        };
        assert!(empty_result_message(&arch).contains("đã tải trước đây"));
        let filtered = Settings {
            match_filters: Some("!is_live".into()),
            language: Lang::Vi,
            ..Default::default()
        };
        assert!(empty_result_message(&filtered).contains("bộ lọc"));
        assert_eq!(
            empty_result_message(&Settings { language: Lang::Vi, ..Default::default() }),
            "Tải xong nhưng không tìm thấy file kết quả"
        );
    }

    #[test]
    fn forget_only_removes_terminal_jobs() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        let manager = JobManager::new(
            Arc::new(rt),
            ToolConfig {
                ytdlp: PathBuf::from("khong-ton-tai-yt-dlp"),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: paths::session_tmp_dir().join("selftest-output"),
            },
        );
        let id = manager.start(
            "https://example.com/x".into(),
            "video".into(),
            FormatMode::Video,
            None,
        );
        // Chưa kết thúc (Queued/Downloading, hoặc đã bị job chạy lỗi đè) —
        // chỉ khi chắc chắn còn đang chạy mới kiểm tra giữ lại được: huỷ một
        // job đang chờ trước khi nó kịp chạy là cách chắc nhất.
        manager.cancel(&id);
        manager.forget(&id);
        assert!(manager.status_of(&id).is_none(), "job đã huỷ phải bị quên");
        let _ = std::fs::remove_dir_all(paths::session_tmp_dir().join(&id));
    }

    #[test]
    fn cookies_file_wins_over_browser() {
        let options = Settings {
            cookie_source: CookieSource::Firefox,
            cookies_file: Some("cookies.txt".into()),
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, None);
        assert!(args.windows(2).any(|w| w == ["--cookies", "cookies.txt"]), "{args:?}");
        assert!(!args.iter().any(|a| a == "--cookies-from-browser"), "{args:?}");
    }

    #[test]
    fn wait_for_video_passes_required_range() {
        let options = Settings {
            wait_for_video: true,
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, None);
        assert!(
            args.windows(2)
                .any(|w| w == ["--wait-for-video", WAIT_FOR_VIDEO_RANGE]),
            "{args:?}"
        );
    }

    #[test]
    fn js_runtimes_flag_is_added_for_recent_ytdlp() {
        let options = Settings {
            js_runtime: JsRuntimeChoice::Auto,
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, Some("2026.11.23"));
        // Chỉ thêm cờ khi máy thực sự có một JS runtime.
        if jsruntime::resolve(JsRuntimeChoice::Auto).is_some() {
            assert!(args.iter().any(|a| a == "--js-runtimes"), "{args:?}");
        }
    }

    #[test]
    fn js_runtimes_flag_is_skipped_for_old_ytdlp() {
        let options = Settings {
            js_runtime: JsRuntimeChoice::Auto,
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, Some("2024.01.01"));
        assert!(!args.iter().any(|a| a == "--js-runtimes"), "{args:?}");
    }

    #[test]
    fn video_codec_picks_h264_and_aac() {
        let options = Settings {
            video_codec: VideoCodec::Compatible,
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, None);
        assert!(args.iter().any(|a| a.contains("acodec^=mp4a")), "{args:?}");
        // Không có format_id: vẫn phải lọc H.264, không rơi về bestvideo trần.
        assert!(
            args.iter().any(|a| a.contains("bestvideo[vcodec^=avc]")),
            "{args:?}"
        );

        let options = Settings {
            video_codec: VideoCodec::Best,
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, None);
        assert!(args.iter().any(|a| a == "bestvideo+bestaudio/best"), "{args:?}");
    }

    #[test]
    fn video_container_and_extra_args_reach_build_args() {
        let options = Settings {
            video_container: VideoContainer::Mkv,
            extra_ytdlp_args: Some("--impersonate chrome -o evil.mkv".into()),
            ..Default::default()
        };
        let args = options.build_args(FormatMode::Video, None, None);
        assert!(
            args.windows(2).any(|w| w == ["--merge-output-format", "mkv"]),
            "{args:?}"
        );
        assert!(
            args.windows(2).any(|w| w == ["--impersonate", "chrome"]),
            "{args:?}"
        );
        assert!(!args.iter().any(|a| a == "evil.mkv"), "{args:?}");
        // Audio không dùng container.
        let args = options.build_args(FormatMode::Audio, None, None);
        assert!(!args.iter().any(|a| a == "--merge-output-format"), "{args:?}");
    }

    #[test]
    fn resume_key_is_stable_and_differs_by_format() {
        let s = Settings::default();
        let a = resume_key("https://x/v", FormatMode::Video, Some("137"), &s);
        assert_eq!(a, resume_key("https://x/v", FormatMode::Video, Some("137"), &s));
        assert!(a.starts_with("resume-"), "{a}");
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("248"), &s)
        );
        assert_ne!(
            a,
            resume_key("https://x/other", FormatMode::Video, Some("137"), &s)
        );
        let mkv = Settings {
            video_container: VideoContainer::Mkv,
            ..Default::default()
        };
        assert_ne!(a, resume_key("https://x/v", FormatMode::Video, Some("137"), &mkv));
        let section = Settings {
            download_sections: Some("60-120".into()),
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &section)
        );
        let compatible = Settings {
            video_codec: VideoCodec::Compatible,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &compatible)
        );
        // Đổi định dạng âm thanh phải ra thư mục resume khác: file MP3 của lượt
        // cũ còn sót trong thư mục cũ không được thành kết quả lượt FLAC.
        let flac = Settings {
            audio_format: AudioFormat::Flac,
            ..Default::default()
        };
        assert_ne!(
            resume_key("https://x/v", FormatMode::Audio, None, &s),
            resume_key("https://x/v", FormatMode::Audio, None, &flac)
        );
        let mp3_128 = Settings {
            mp3_quality: crate::settings::Mp3Quality::Low128,
            ..Default::default()
        };
        assert_ne!(
            resume_key("https://x/v", FormatMode::Audio, None, &s),
            resume_key("https://x/v", FormatMode::Audio, None, &mp3_128)
        );
        // Đổi phụ đề phải ra thư mục khác: file phụ đề cũ (x.vi.vtt) sót lại
        // trong thư mục cũ không được thành kết quả của lượt không phụ đề.
        let separate_subs = Settings {
            subtitle_separate: true,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &separate_subs)
        );
        let fr_subs = Settings {
            subtitle_separate: true,
            subtitle_langs: Some("fr".into()),
            ..Default::default()
        };
        assert_ne!(
            resume_key("https://x/v", FormatMode::Video, Some("137"), &separate_subs),
            resume_key("https://x/v", FormatMode::Video, Some("137"), &fr_subs)
        );
        let converted = Settings {
            subtitle_separate: true,
            convert_subs: Some("srt".into()),
            ..Default::default()
        };
        assert_ne!(
            resume_key("https://x/v", FormatMode::Video, Some("137"), &separate_subs),
            resume_key("https://x/v", FormatMode::Video, Some("137"), &converted)
        );
        // Đổi tuỳ chọn nhúng/cắt phải ra thư mục khác: file đã ghép của lượt
        // cũ còn sót không được thành kết quả khi bỏ SponsorBlock hay tắt
        // nhúng thumbnail.
        let no_thumb = Settings {
            embed_thumbnail: true,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &no_thumb)
        );
        let sb = Settings {
            sponsorblock: crate::settings::SponsorBlockMode::Remove,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &sb)
        );
        let split = Settings {
            split_chapters: true,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &split)
        );
        // Chọn lọc nội dung cũng đổi kết quả: file sót trong thư mục resume
        // không được thành kết quả của lượt đã đổi các tuỳ chọn này.
        let live = Settings {
            live_from_start: true,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &live)
        );
        let filtered = Settings {
            match_filters: Some("!is_live".into()),
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &filtered)
        );
        let archive = Settings {
            download_archive: true,
            ..Default::default()
        };
        assert_ne!(
            a,
            resume_key("https://x/v", FormatMode::Video, Some("137"), &archive)
        );
    }

    #[test]
    fn progress_updates_percentage_and_speed() {
        let mut j = job(FormatMode::Video);
        let parts = progress("downloading", "500", "1000", "250", "2");
        apply_progress(&mut j, &parts);
        assert_eq!(j.downloaded, 500);
        assert_eq!(j.total, 1000);
        assert_eq!(j.percent, 50.0);
        assert_eq!(j.speed, 250.0);
        assert_eq!(j.eta, 2);
        assert_eq!(j.stream_index, 0);
        assert_eq!(j.stream_label(), "Đang tải video");
    }

    #[test]
    fn progress_detects_switch_to_audio_stream() {
        let mut j = job(FormatMode::Video);
        // Luồng video chạy tới 1000/1000.
        let parts = progress("downloading", "1000", "1000", "250", "0");
        apply_progress(&mut j, &parts);
        assert_eq!(j.percent, 100.0);
        assert_eq!(j.stream_label(), "Đang tải video");

        // Luồng âm thanh bắt đầu: số byte tụt xuống 100/200.
        let parts = progress("downloading", "100", "200", "250", "1");
        apply_progress(&mut j, &parts);
        assert_eq!(j.stream_index, 1);
        assert_eq!(j.stream_label(), "Đang tải âm thanh");
        // Tổng cộng dồn: 1000 byte video + 100 byte âm thanh trên 1200 byte.
        assert_eq!(j.downloaded, 1100);
        assert_eq!(j.total, 1200);
        assert!((j.percent - 91.66).abs() < 0.1);
    }

    #[test]
    fn progress_reset_mid_stream_is_retry_not_new_stream() {
        let mut j = job(FormatMode::Video);
        apply_progress(&mut j, &progress("downloading", "800", "1000", "250", "2"));
        // Tải lại giữa chừng: byte tụt xuống nhưng luồng chưa xong.
        apply_progress(&mut j, &progress("downloading", "100", "1000", "250", "5"));
        assert_eq!(j.stream_index, 0);
        assert_eq!(j.stream_label(), "Đang tải video");
        assert_eq!(j.downloaded, 100);
        assert_eq!(j.total, 1000);
    }

    #[test]
    fn progress_reset_with_unknown_total_is_retry_not_new_stream() {
        let mut j = job(FormatMode::Video);
        // Không có tổng lẫn ước lượng: byte tụt giữa chừng là thử tải lại.
        let before: Vec<&str> = vec!["downloading", "800", "NA", "NA", "250", "2"];
        apply_progress(&mut j, &before);
        let after: Vec<&str> = vec!["downloading", "100", "NA", "NA", "250", "5"];
        apply_progress(&mut j, &after);
        assert_eq!(j.stream_index, 0);
        assert_eq!(j.stream_label(), "Đang tải video");
        assert_eq!(j.done_bytes, 0);
        assert_eq!(j.downloaded, 100);
    }

    #[test]
    fn progress_finished_switches_stream_before_estimate_reached() {
        let mut j = job(FormatMode::Video);
        // Estimate 1000 (parts[3]) nhưng luồng dừng ở 950 rồi báo finished.
        let est: Vec<&str> = vec!["downloading", "950", "NA", "1000", "250", "0"];
        apply_progress(&mut j, &est);
        assert_eq!(j.stream_total, 1000);
        assert_eq!(j.stream_downloaded, 950);
        let fin: Vec<&str> = vec!["finished", "950", "NA", "1000", "0", "0"];
        apply_progress(&mut j, &fin);
        assert_eq!(j.stream_index, 0);
        apply_progress(&mut j, &progress("downloading", "100", "200", "250", "1"));
        assert_eq!(j.stream_index, 1);
        assert_eq!(j.stream_label(), "Đang tải âm thanh");
    }

    /// Nhánh khác ổ đĩa (rename thất bại) không chạy trong test thường vì
    /// mọi thư mục tạm cùng ổ; gọi thẳng helper để kiểm tra hủy giữa chừng
    /// dọn sạch cả file đích lẫn file tạm `.part-*`.
    #[tokio::test]
    async fn copy_to_output_cancel_leaves_no_files() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-copy-cancel-test");
        let _ = std::fs::remove_dir_all(&base);
        let tmp_dir = base.join("tmp");
        let out_dir = base.join("out");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();
        let source = tmp_dir.join("video.mp4");
        // Lớn hơn một khối 1 MB: hủy xảy ra sau khi đã chép dữ liệu thật.
        std::fs::write(&source, vec![7u8; 1024 * 1024 + 1]).unwrap();
        let dest = out_dir.join("video.mp4");
        std::fs::write(&dest, b"").unwrap();

        let checks = std::cell::Cell::new(0usize);
        let result = copy_to_output(
            &source,
            dest.clone(),
            &out_dir,
            "video",
            ".mp4",
            "video.mp4",
            || {
                let n = checks.get();
                checks.set(n + 1);
                n >= 1
            },
            Lang::Vi,
        )
        .await;

        assert!(result.is_err());
        assert!(!dest.exists(), "đích còn sau khi hủy");
        let leftovers: Vec<_> = std::fs::read_dir(&out_dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(leftovers.is_empty(), "còn sót file: {leftovers:?}");
        assert!(source.is_file(), "nguồn phải còn để tải lại");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Hai job cùng tên chạy song song phải dùng hai file tạm khác nhau:
    /// chung một `.part-<pid>` thì byte của hai nguồn trộn vào nhau.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn copy_to_output_same_dest_concurrently_keeps_both_copies() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-copy-race-test");
        let _ = std::fs::remove_dir_all(&base);
        let tmp_dir = base.join("tmp");
        let out_dir = base.join("out");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();
        let one = tmp_dir.join("one.mp4");
        let two = tmp_dir.join("two.mp4");
        std::fs::write(&one, vec![b'a'; 1024 * 1024 + 1]).unwrap();
        std::fs::write(&two, vec![b'b'; 1024 * 1024 + 1]).unwrap();
        let dest = out_dir.join("video.mp4");
        std::fs::write(&dest, b"").unwrap();

        // Chờ cả hai đã mở file tạm rồi mới chép: ép đua xảy ra đúng chỗ.
        // Phải chạy trên hai task (hai worker) — barrier chặn cả luồng, gọi
        // trực tiếp trong `join!` sẽ tự khoá nhau.
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let run = |src: PathBuf,
                   dest: PathBuf,
                   out_dir: PathBuf,
                   gate: std::sync::Arc<std::sync::Barrier>,
                   entered: std::sync::Arc<std::sync::atomic::AtomicBool>| async move {
            copy_to_output(
                &src,
                dest,
                &out_dir,
                "video",
                ".mp4",
                "video.mp4",
                move || {
                    if !entered.swap(true, std::sync::atomic::Ordering::SeqCst) {
                        gate.wait();
                    }
                    false
                },
                Lang::Vi,
            )
            .await
        };
        let entered = || std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (a, b) = tokio::join!(
            tokio::spawn(run(
                one,
                dest.clone(),
                out_dir.clone(),
                std::sync::Arc::clone(&barrier),
                entered()
            )),
            tokio::spawn(run(
                two,
                dest.clone(),
                out_dir.clone(),
                std::sync::Arc::clone(&barrier),
                entered()
            )),
        );
        let a = a.unwrap();
        let b = b.unwrap();

        assert!(a.is_ok(), "{a:?}");
        assert!(b.is_ok(), "{b:?}");
        let files: Vec<_> = std::fs::read_dir(&out_dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert_eq!(files.len(), 2, "phải còn đủ hai bản sao: {files:?}");
        let mut contents: Vec<Vec<u8>> = files
            .iter()
            .map(|p| std::fs::read(p).unwrap())
            .collect();
        contents.sort();
        assert_eq!(contents[0], vec![b'a'; 1024 * 1024 + 1]);
        assert_eq!(contents[1], vec![b'b'; 1024 * 1024 + 1]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn move_to_output_collision_gets_counter_suffix() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-move-collision-test");
        let _ = std::fs::remove_dir_all(&base);
        let tmp_dir = base.join("tmp");
        let out_dir = base.join("out");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();
        std::fs::write(out_dir.join("video.mp4"), b"cu").unwrap();
        let source = tmp_dir.join("video.mp4");
        std::fs::write(&source, b"moi").unwrap();
        let dest = move_to_output(&source, &tmp_dir, &out_dir, "t", || false, Lang::Vi)
            .await
            .expect("phải chuyển được file");
        assert!(dest.ends_with("video (1).mp4"), "{dest:?}");
        assert_eq!(std::fs::read(&dest).unwrap(), b"moi");
        assert_eq!(std::fs::read(out_dir.join("video.mp4")).unwrap(), b"cu");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn move_produced_continues_after_a_failed_file() {
        // File giữa lỗi không được làm mất các file còn lại: các file khác
        // vẫn phải chuyển sang thư mục lưu, lỗi đầu được giữ để báo.
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-move-produced-test");
        let _ = std::fs::remove_dir_all(&base);
        let tmp_dir = base.join("tmp");
        let out_dir = base.join("out");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        std::fs::write(tmp_dir.join("good1.mp4"), b"1").unwrap();
        std::fs::write(tmp_dir.join("good2.mp4"), b"2").unwrap();
        let files = vec![
            tmp_dir.join("good1.mp4"),
            tmp_dir.join("missing.mp4"),
            tmp_dir.join("good2.mp4"),
        ];
        let outcome = move_produced_files(&files, &tmp_dir, &out_dir, "t", Lang::Vi, || false).await;
        match outcome {
            MoveProduced::Done {
                moved,
                first_error,
            } => {
                assert_eq!(moved.len(), 2, "{moved:?}");
                assert!(first_error.is_some());
                assert!(out_dir.join("good1.mp4").is_file());
                assert!(out_dir.join("good2.mp4").is_file());
            }
            other => panic!("kỳ vọng Done đi kèm lỗi đầu, có {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn copy_to_same_path_is_rejected_and_keeps_contents() {
        // "Lưu thành…" gợi ý sẵn đúng tên file trong đúng thư mục: người dùng
        // xác nhận ghi đè mà dest == src thì fs::copy sẽ truncate rồi đọc EOF.
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-copy-same-test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("video.mp4");
        std::fs::write(&file, b"noi-dung-goc").unwrap();

        assert!(copy_to(&file, &file.clone(), Lang::Vi).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"noi-dung-goc");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn copy_to_overwrites_dest_and_leaves_no_temp_file() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-copy-overwrite-test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("src.mp4");
        let dest = base.join("dest.mp4");
        std::fs::write(&src, b"noi-dung-moi").unwrap();
        std::fs::write(&dest, b"cu").unwrap();
        copy_to(&src, &dest, Lang::Vi).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"noi-dung-moi");
        let leftovers: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(leftovers.len(), 2, "{leftovers:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn js_none_disables_runtimes_on_recent_ytdlp() {
        let args = js_runtime_args(JsRuntimeChoice::None, Some("2026.11.23"));
        assert_eq!(args, vec!["--no-js-runtimes".to_string()]);
        assert!(js_runtime_args(JsRuntimeChoice::None, Some("2024.01.01")).is_empty());
        assert!(js_runtime_args(JsRuntimeChoice::None, None).is_empty());
    }

    #[test]
    fn audio_mode_is_always_audio_stream() {
        let j = job(FormatMode::Audio);
        assert_eq!(j.stream_label(), "Đang tải âm thanh");
    }

    #[test]
    fn queued_jobs_are_reported_as_waiting() {
        let j = JobStatus::Queued;
        assert_eq!(j.label(Lang::Vi), "Đang chờ");
        assert_eq!(j.label(Lang::En), "Queued");
        assert_eq!(JobStatus::Downloading.label(Lang::En), "Downloading");
        assert_eq!(JobStatus::Merging.label(Lang::En), "Processing");
        assert_eq!(JobStatus::Done.label(Lang::En), "Done");
        assert_eq!(JobStatus::Error.label(Lang::En), "Error");
        assert_eq!(JobStatus::Cancelled.label(Lang::Vi), "Đã huỷ");
        assert_eq!(JobStatus::Cancelled.label(Lang::En), "Cancelled");
    }

    /// Hàng chờ phải được xử lý hết: job vượt giới hạn chạy song song vẫn
    /// được chạy sau (không bị bỏ rơi).
    #[test]
    fn scheduler_drains_the_queue() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        rt.block_on(async {
            // Lặp nhiều vòng: lỗi cũ (gọi schedule() trước khi thả slot) chỉ
            // kẹt hàng chờ khi cả 3 job đầu cùng kết thúc một lúc — một vòng
            // đơn lẻ có thể bỏ sót.
            for round in 0..20 {
                let manager = JobManager::new_current(ToolConfig {
                    // Đường dẫn không tồn tại → mỗi job sẽ báo lỗi ngay.
                    ytdlp: PathBuf::from("khong-ton-tai-yt-dlp"),
                    ffmpeg: None,
                    ytdlp_version: None,
                    output_dir: paths::session_tmp_dir().join("selftest-output"),
                });

                let ids: Vec<String> = (0..5)
                    .map(|i| {
                        manager.start(
                            format!("https://example.com/r{round}/{i}"),
                            format!("video {round}-{i}"),
                            FormatMode::Video,
                            None,
                        )
                    })
                    .collect();

                for id in &ids {
                    assert_eq!(
                        wait_terminal(&manager, id).await,
                        JobStatus::Error,
                        "vòng {round}: job {id} không kết thúc bằng lỗi như kỳ vọng"
                    );
                }
            }
        });
    }

    async fn wait_terminal(manager: &JobManager, id: &str) -> JobStatus {
        for _ in 0..400 {
            if let Some(j) = manager.find(id) {
                if matches!(
                    j.status,
                    JobStatus::Error | JobStatus::Done | JobStatus::Cancelled
                ) {
                    return j.status;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("job {id} không tới trạng thái cuối");
    }

    /// End-to-end với yt-dlp giả (biên dịch từ một đoạn Rust nhỏ bằng rustc,
    /// không cần script theo hệ điều hành): phát dòng tiến độ `__DL__`, tạo
    /// file ở thư mục tạm của job rồi thoát 0. Kiểm chứng cả đường thành
    /// công (file tới thư mục lưu) lẫn huỷ giữa chừng (không còn file nào).
    /// Chế độ ngủ bật bằng biến môi trường nên hai pha phải chạy tuần tự
    /// trong một test, không đặt biến dùng chung giữa các test song song.
    #[test]
    fn run_job_with_fake_ytdlp_downloads_and_cancels() {
        let base = std::env::temp_dir().join("rust-yt-dlp-gui-fake-ytdlp-test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("fake_yt_dlp.rs");
        std::fs::write(
            &src,
            r#"
use std::io::Write;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "-o" {
            out = args.get(i + 1).cloned();
        }
        i += 1;
    }
    println!("__DL__|downloading|500|1000|NA|100|5");
    let _ = std::io::stdout().flush();
    if std::env::var("FAKE_YTDLP_SLEEP").is_ok() {
        std::thread::sleep(std::time::Duration::from_secs(60));
        return;
    }
    let Some(o) = out.as_ref() else { return };
    let dest = std::path::Path::new(o).parent().unwrap();
    if std::env::var("FAKE_YTDLP_FAIL").is_ok() {
        // Có file hoàn chỉnh trong thư mục tạm rồi thoát lỗi: nhánh lỗi giữ
        // thư mục tạm để lượt sau resume từ file dở dang.
        std::fs::write(dest.join("fake.mp4"), b"fake-video").unwrap();
        std::process::exit(1);
    }
    if std::env::var("FAKE_YTDLP_FRAGMENT").is_ok() {
        // Chỉ có mảnh chưa ghép, thoát 0: app phải báo lỗi thiếu ffmpeg.
        std::fs::write(dest.join("fake.f140.mp4"), b"fragment").unwrap();
        return;
    }
    if std::env::var("FAKE_YTDLP_EMPTY").is_ok() {
        // Thoát 0 mà không ghi file nào (archive/bộ lọc bỏ qua video).
        return;
    }
    std::fs::write(dest.join("fake.mp4"), b"fake-video").unwrap();
    println!("__DL__|finished|1000|1000|NA|100|0");
}
"#,
        )
        .unwrap();
        let exe_name = if cfg!(windows) {
            "fake-yt-dlp.exe"
        } else {
            "fake-yt-dlp"
        };
        let fake = base.join(exe_name);
        let built = std::process::Command::new("rustc")
            .arg(&src)
            .arg("-o")
            .arg(&fake)
            .status()
            .expect("không chạy được rustc để biên dịch yt-dlp giả");
        assert!(built.success(), "rustc biên dịch yt-dlp giả thất bại");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                &fake,
                std::fs::Permissions::from_mode(0o755),
            );
        }

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        rt.block_on(async {
            // Pha 1: tải thành công.
            std::env::remove_var("FAKE_YTDLP_SLEEP");
            let out_dir = base.join("out-ok");
            std::fs::create_dir_all(&out_dir).unwrap();
            let manager = JobManager::new_current(ToolConfig {
                ytdlp: fake.clone(),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: out_dir.clone(),
            });
            let id = manager.start(
                "https://example.com/fake".into(),
                "fake video".into(),
                FormatMode::Video,
                None,
            );
            assert_eq!(wait_terminal(&manager, &id).await, JobStatus::Done);
            let job = manager.find(&id).expect("job biến mất sau khi xong");
            let path = job.path.clone().expect("job xong nhưng không có path");
            assert_eq!(path.parent(), Some(out_dir.as_path()));
            assert_eq!(std::fs::read(&path).unwrap(), b"fake-video");

            // Pha 2: yt-dlp giả treo, huỷ giữa chừng.
            std::env::set_var("FAKE_YTDLP_SLEEP", "1");
            let out_dir2 = base.join("out-cancel");
            std::fs::create_dir_all(&out_dir2).unwrap();
            let manager2 = JobManager::new_current(ToolConfig {
                ytdlp: fake.clone(),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: out_dir2.clone(),
            });
            let id2 = manager2.start(
                "https://example.com/fake-slow".into(),
                "fake slow".into(),
                FormatMode::Video,
                None,
            );
            let mut downloading = false;
            for _ in 0..400 {
                if matches!(
                    manager2.find(&id2).map(|j| j.status),
                    Some(JobStatus::Downloading | JobStatus::Merging)
                ) {
                    downloading = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            assert!(downloading, "job ngủ không tới trạng thái đang tải");
            manager2.cancel(&id2);
            assert_eq!(wait_terminal(&manager2, &id2).await, JobStatus::Cancelled);
            std::env::remove_var("FAKE_YTDLP_SLEEP");
            assert_eq!(
                output_entry_count(&out_dir2),
                0,
                "job bị huỷ không được để lại file trong thư mục lưu"
            );
            assert_no_recovered_in(&out_dir2);

            // Pha 3: yt-dlp thoát lỗi sau khi đã ghi file vào thư mục tạm.
            std::env::set_var("FAKE_YTDLP_FAIL", "1");
            let out_dir3 = base.join("out-error");
            std::fs::create_dir_all(&out_dir3).unwrap();
            let manager3 = JobManager::new_current(ToolConfig {
                ytdlp: fake.clone(),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: out_dir3.clone(),
            });
            let id3 = manager3.start(
                "https://example.com/fake-error".into(),
                "fake error".into(),
                FormatMode::Video,
                None,
            );
            assert_eq!(wait_terminal(&manager3, &id3).await, JobStatus::Error);
            std::env::remove_var("FAKE_YTDLP_FAIL");
            assert_eq!(output_entry_count(&out_dir3), 0);
            assert_no_recovered_in(&out_dir3);
            // Thư mục resume thật (theo khoá URL+format) phải còn để tải lại
            // nối tiếp; đường dẫn theo id job cũ không còn tồn tại nên không
            // kiểm tra bằng nó nữa.
            let resume3 = paths::tmp_root_for(&out_dir3).join(resume_key(
                "https://example.com/fake-error",
                FormatMode::Video,
                None,
                &Settings::default(),
            ));
            assert!(
                resume3.join("fake.mp4").is_file(),
                "lượt lỗi phải giữ thư mục resume: {resume3:?}"
            );
            let _ = std::fs::remove_dir_all(&resume3);

            // Pha 4: chỉ có mảnh chưa ghép, thoát 0 nhưng không có kết quả.
            std::env::set_var("FAKE_YTDLP_FRAGMENT", "1");
            let out_dir4 = base.join("out-fragment");
            std::fs::create_dir_all(&out_dir4).unwrap();
            let manager4 = JobManager::new_current(ToolConfig {
                ytdlp: fake.clone(),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: out_dir4.clone(),
            });
            let id4 = manager4.start(
                "https://example.com/fake-fragment".into(),
                "fake fragment".into(),
                FormatMode::Video,
                None,
            );
            assert_eq!(wait_terminal(&manager4, &id4).await, JobStatus::Error);
            std::env::remove_var("FAKE_YTDLP_FRAGMENT");
            assert_eq!(output_entry_count(&out_dir4), 0);
            assert_no_recovered_in(&out_dir4);
            // Chỉ còn mảnh chưa ghép: giữ lại để cài ffmpeg xong ghép tiếp.
            let resume4 = paths::tmp_root_for(&out_dir4).join(resume_key(
                "https://example.com/fake-fragment",
                FormatMode::Video,
                None,
                &Settings::default(),
            ));
            assert!(
                resume4.join("fake.f140.mp4").is_file(),
                "thiếu ffmpeg phải giữ mảnh đã tải: {resume4:?}"
            );
            let _ = std::fs::remove_dir_all(&resume4);

            // Pha 5: thoát 0 nhưng không có file nào (bị archive/lọc bỏ qua).
            std::env::set_var("FAKE_YTDLP_EMPTY", "1");
            let out_dir5 = base.join("out-empty");
            std::fs::create_dir_all(&out_dir5).unwrap();
            let manager5 = JobManager::new_current(ToolConfig {
                ytdlp: fake.clone(),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: out_dir5.clone(),
            });
            let id5 = manager5.start(
                "https://example.com/fake-empty".into(),
                "fake empty".into(),
                FormatMode::Video,
                None,
            );
            assert_eq!(wait_terminal(&manager5, &id5).await, JobStatus::Error);
            std::env::remove_var("FAKE_YTDLP_EMPTY");
            assert_eq!(output_entry_count(&out_dir5), 0);
            assert_no_recovered_in(&out_dir5);
            wait_path_gone(
                &paths::tmp_root_for(&out_dir5).join(resume_key(
                    "https://example.com/fake-empty",
                    FormatMode::Video,
                    None,
                    &Settings::default(),
                )),
            )
            .await;
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Entry trong thư mục lưu, bỏ gốc tmp ẩn `.yt-dlp-gui-tmp`: gốc này
    /// còn sót hợp lệ khi `recovered/` trong đó chưa rỗng.
    fn output_entry_count(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name() != ".yt-dlp-gui-tmp")
            .count()
    }

    /// Pha huỷ/lỗi ở trên không dính lỗi chuyển file nên không được tạo
    /// `recovered` trong gốc tmp ẩn (gốc có thể vô hình khi cùng ổ).
    fn assert_no_recovered_in(dir: &Path) {
        assert!(
            !dir.join(".yt-dlp-gui-tmp").join("recovered").exists(),
            "job này không được tạo recovered trong thư mục lưu"
        );
    }

    async fn wait_path_gone(path: &Path) {
        for _ in 0..400 {
            if !path.exists() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("{} vẫn còn sau khi job kết thúc", path.display());
    }

    /// Huỷ một job còn đang chờ trong hàng: job đó không được chạy, và
    /// slot của nó phải được trả lại để job sau vẫn chạy được.
    #[test]
    fn cancelled_queued_job_never_runs_and_frees_its_slot() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        rt.block_on(async {
            let manager = JobManager::new_current(ToolConfig {
                // Đường dẫn không tồn tại → job nào chạy cũng báo lỗi ngay.
                ytdlp: PathBuf::from("khong-ton-tai-yt-dlp"),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: paths::session_tmp_dir().join("selftest-output"),
            });

            let ids: Vec<String> = (0..5)
                .map(|i| {
                    manager.start(
                        format!("https://example.com/{i}"),
                        format!("video {i}"),
                        FormatMode::Video,
                        None,
                    )
                })
                .collect();
            // Job cuối còn đang chờ (chỉ 3 slot chạy cùng lúc): huỷ ngay.
            manager.cancel(&ids[4]);

            for id in &ids[..4] {
                assert_eq!(wait_terminal(&manager, id).await, JobStatus::Error);
            }
            assert_eq!(
                wait_terminal(&manager, &ids[4]).await,
                JobStatus::Cancelled
            );

            // Slot đã được trả: một job mới vẫn chạy (và lỗi vì thiếu yt-dlp).
            let extra = manager.start(
                "https://example.com/extra".into(),
                "extra".into(),
                FormatMode::Video,
                None,
            );
            assert_eq!(wait_terminal(&manager, &extra).await, JobStatus::Error);

            // Mọi job đã kết thúc: bộ đếm slot phải về 0, không rò chỗ.
            // Job báo lỗi ngay khi còn đang dọn thư mục tạm, slot chỉ trả
            // ở đoạn bao ngoài `run_job` nên phải chờ chứ không chốt ngay.
            for _ in 0..400 {
                if manager.sched.lock().expect("sched bị hỏng").running == 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            assert_eq!(manager.sched.lock().expect("sched bị hỏng").running, 0);
        });
    }

    /// Job phải giữ tuỳ chọn lúc bấm tải, không lấy tuỳ chọn mới khi hết
    /// lượt chờ (đổi cài đặt giữa lúc xếp hàng không được đổi phiên đã hẹn).
    #[test]
    fn job_keeps_options_from_start_time() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        let manager = JobManager::new(
            Arc::new(rt),
            ToolConfig {
                ytdlp: PathBuf::from("khong-ton-tai-yt-dlp"),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: paths::session_tmp_dir().join("selftest-output"),
            },
        );
        manager.set_options(Settings {
            proxy: Some("socks5://127.0.0.1:1080".into()),
            ..Default::default()
        });
        let id = manager.start(
            "https://example.com/x".into(),
            "video".into(),
            FormatMode::Video,
            None,
        );
        manager.set_options(Settings {
            proxy: Some("socks5://127.0.0.1:9999".into()),
            ..Default::default()
        });
        let job = manager.find(&id).expect("job không còn tồn tại");
        assert_eq!(job.options.proxy.as_deref(), Some("socks5://127.0.0.1:1080"));
        let _ = std::fs::remove_dir_all(paths::session_tmp_dir().join(&id));
    }

    #[test]
    fn statuses_returns_only_requested_jobs() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("không tạo được runtime");
        let manager = JobManager::new(
            Arc::new(rt),
            ToolConfig {
                ytdlp: PathBuf::from("khong-ton-tai-yt-dlp"),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: paths::session_tmp_dir().join("selftest-output"),
            },
        );
        let id = manager.start(
            "https://example.com/x".into(),
            "video".into(),
            FormatMode::Video,
            None,
        );
        let map = manager.statuses(&[id.clone(), "khong-co-job".to_string()]);
        assert_eq!(map.len(), 1);
        assert!(map.contains_key(&id));
        assert!(manager.statuses(&[]).is_empty());
        let _ = std::fs::remove_dir_all(paths::session_tmp_dir().join(&id));
    }

    #[test]
    fn sched_guard_releases_slot_and_reschedules_on_drop() {
        // Guard trả ô + lên lịch lại khi rơi khỏi phạm vi — kể cả khi
        // `run_job` panic và không chạy tới lệnh schedule() thủ công.
        let sched = Arc::new(Mutex::new(SchedulerState {
            running: 1,
            pending: VecDeque::from(["job-khong-ton-tai".to_string()]),
        }));
        let ctx = RunCtx {
            jobs: Arc::new(Mutex::new(Vec::new())),
            children: Arc::new(Mutex::new(HashMap::new())),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
            config: Arc::new(Mutex::new(ToolConfig {
                ytdlp: PathBuf::new(),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: PathBuf::new(),
            })),
            sched: Arc::clone(&sched),
            spawner: Spawner::Current,
        };
        {
            let _guard = SchedGuard {
                sched: Arc::clone(&sched),
                ctx: ctx.clone(),
            };
        }
        let state = sched.lock().unwrap();
        assert_eq!(state.running, 0);
        assert!(state.pending.is_empty(), "job chờ phải được schedule lại");
    }
}
