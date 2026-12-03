//! Quản lý các phiên tải: chạy yt-dlp, theo dõi tiến trình, hủy và chuyển file ra thư mục lưu.

use anyhow::Result;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

use crate::info::friendly_error;
use crate::paths;
use crate::settings::{CookieSource, Mp3Quality};

/// Số phiên tải được chạy đồng thời. Các phiên còn lại giữ trạng thái
/// "Đang chờ" và vẫn huỷ được.
pub const MAX_CONCURRENT_DOWNLOADS: usize = 3;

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
    pub fn label(self) -> &'static str {
        match self {
            JobStatus::Queued => "Đang chờ",
            JobStatus::Downloading => "Đang tải",
            JobStatus::Merging => "Đang xử lý",
            JobStatus::Done => "Hoàn tất",
            JobStatus::Error => "Lỗi",
            JobStatus::Cancelled => "Đã hủy",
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
}

impl Job {
    /// Tên giai đoạn hiển thị cho người dùng.
    ///
    /// Video tải gồm hai luồng nối tiếp (video rồi âm thanh) nên cần nói rõ
    /// đang ở luồng nào, tránh nhảy thanh tiến trình về 0% giữa chừng.
    pub fn stream_label(&self) -> &'static str {
        match self.mode {
            FormatMode::Audio => "Đang tải âm thanh",
            FormatMode::Video => {
                if self.stream_index == 0 {
                    "Đang tải video"
                } else {
                    "Đang tải âm thanh"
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
    pub output_dir: PathBuf,
}

/// Tuỳ chọn tải xuống do người dùng chọn (không phải cấu hình đường dẫn).
#[derive(Clone, Default)]
pub struct DownloadOptions {
    pub mp3_quality: Mp3Quality,
    pub cookie_source: CookieSource,
    /// Mẫu tên file cho yt-dlp, ví dụ `%(uploader)s - %(title)s.%(ext)s`.
    pub filename_template: Option<String>,
    pub proxy: Option<String>,
    pub rate_limit: Option<String>,
    pub embed_subtitles: bool,
    pub embed_thumbnail: bool,
}

/// Cách spawn tác vụ nền.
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

/// Hàng chờ và số phiên đang chạy.
#[derive(Default)]
struct SchedulerState {
    running: usize,
    pending: VecDeque<String>,
}

pub struct JobManager {
    pub jobs: Arc<Mutex<Vec<Job>>>,
    children: Arc<Mutex<HashMap<String, Child>>>,
    cancelled: Arc<Mutex<HashSet<String>>>,
    config: Arc<Mutex<ToolConfig>>,
    options: Arc<Mutex<DownloadOptions>>,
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
            options: Arc::new(Mutex::new(DownloadOptions::default())),
            sched: Arc::new(Mutex::new(SchedulerState::default())),
            spawner,
        }
    }

    pub fn set_config(&self, config: ToolConfig) {
        if let Ok(mut cur) = self.config.lock() {
            *cur = config;
        }
    }

    /// Chỉ đổi đường dẫn công cụ, giữ nguyên thư mục lưu.
    pub fn set_tools(&self, ytdlp: PathBuf, ffmpeg: Option<PathBuf>) {
        if let Ok(mut cur) = self.config.lock() {
            cur.ytdlp = ytdlp;
            cur.ffmpeg = ffmpeg;
        }
    }

    /// Chỉ đổi thư mục lưu, giữ nguyên đường dẫn công cụ.
    pub fn set_output_dir(&self, dir: PathBuf) {
        if let Ok(mut cur) = self.config.lock() {
            cur.output_dir = dir;
        }
    }

    /// Cập nhật tuỳ chọn tải xuống (chất lượng MP3, cookie, proxy…).
    pub fn set_options(&self, options: DownloadOptions) {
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
        let job = Job {
            id: id.clone(),
            url: url.clone(),
            title: title.clone(),
            mode,
            format_id: format_id.clone(),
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

    /// Hủy một phiên tải đang chạy (hoặc đang chờ).
    pub fn cancel(&self, id: &str) {
        if let Ok(mut set) = self.cancelled.lock() {
            set.insert(id.to_string());
        }
        // Nếu phiên còn trong hàng chờ thì bỏ khỏi hàng.
        if let Ok(mut sched) = self.sched.lock() {
            sched.pending.retain(|pending| pending != id);
        }
        if let Ok(mut children) = self.children.lock() {
            if let Some(child) = children.get_mut(id) {
                let _ = child.start_kill();
            }
        }
        self.update(id, |job| {
            if job.status != JobStatus::Done {
                job.status = JobStatus::Cancelled;
                job.error = None;
            }
        });
    }

    /// Cập nhật một trường của job.
    pub fn update<F: FnOnce(&mut Job)>(&self, id: &str, f: F) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
                f(job);
            }
        }
    }

    /// Khởi động những phiên đang chờ khi còn chỗ trống.
    fn schedule(&self) {
        let ctx = RunCtx {
            jobs: Arc::clone(&self.jobs),
            children: Arc::clone(&self.children),
            cancelled: Arc::clone(&self.cancelled),
            config: Arc::clone(&self.config),
            options: Arc::clone(&self.options),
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
    options: Arc<Mutex<DownloadOptions>>,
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

    /// Lấy thông tin cần để chạy một phiên đang chờ.
    fn job_params(&self, id: &str) -> Option<(String, String, FormatMode, Option<String>)> {
        let jobs = self.jobs.lock().ok()?;
        jobs.iter()
            .find(|j| j.id == id)
            .map(|j| (j.url.clone(), j.title.clone(), j.mode, j.format_id.clone()))
    }

    /// Chạy các phiên đang chờ, tối đa `MAX_CONCURRENT_DOWNLOADS` phiên cùng lúc.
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

            let Some((url, title, mode, format_id)) = self.job_params(&id) else {
                self.release_slot();
                continue;
            };

            let ctx = self.clone();
            let task_id = id.clone();
            self.spawner.spawn(async move {
                run_job(ctx.clone(), task_id, url, title, mode, format_id).await;
                ctx.release_slot();
                ctx.schedule();
            });
        }
    }

    /// Trả lại một chỗ trống cho hàng chờ.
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
) {
    let tmp_dir = paths::tmp_dir().join(&id);
    if let Err(e) = tokio::fs::create_dir_all(&tmp_dir).await {
        ctx.patch(&id, |j| {
            j.status = JobStatus::Error;
            j.error = Some(format!("Không tạo được thư mục tải về: {e}"));
        });
        return;
    }

    let config = ctx
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_else(|_| ToolConfig {
            ytdlp: PathBuf::from("yt-dlp"),
            ffmpeg: None,
            output_dir: paths::default_output_dir(),
        });
    let options = ctx
        .options
        .lock()
        .map(|o| o.clone())
        .unwrap_or_default();

    let mut cmd = Command::new(&config.ytdlp);
    cmd.arg("--no-playlist")
        .arg("--newline")
        .arg("--no-warnings")
        .arg("--progress-template")
        .arg("download:__DL__|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s")
        .arg("--progress-template")
        .arg("postprocess:__PP__|%(progress.status)s");

    // yt-dlp là chương trình Python: mặc định nó ghi stdout/stderr theo code page
    // của Windows (cp1252/cp437) chứ không phải UTF-8, nên tiêu đề có dấu sẽ ra
    // byte không hợp lệ. Ép UTF-8 để app đọc được mọi tiêu đề.
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.env("PYTHONUTF8", "1");

    // Mẫu tên file: mặc định yt-dlp đặt tên theo tiêu đề trong thư mục tạm,
    // sau đó app sẽ đổi tên khi chuyển file ra thư mục lưu.
    let template = options
        .filename_template
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let out_name = template.unwrap_or(DEFAULT_FILENAME_TEMPLATE);
    cmd.arg("-o").arg(tmp_dir.join(out_name));

    match mode {
        FormatMode::Audio => {
            cmd.arg("-x")
                .arg("--audio-format")
                .arg("mp3")
                .arg("--audio-quality")
                .arg(options.mp3_quality.audio_quality());
        }
        FormatMode::Video => {
            let selector = match format_id.as_deref() {
                Some(fid) => format!("{fid}+bestaudio/best"),
                None => "bestvideo+bestaudio/best".to_string(),
            };
            cmd.arg("-f").arg(selector).arg("--merge-output-format").arg("mp4");
        }
    }

    if let Some(browser) = options.cookie_source.browser() {
        cmd.arg("--cookies-from-browser").arg(browser);
    }
    if let Some(proxy) = options.proxy.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        cmd.arg("--proxy").arg(proxy);
    }
    if let Some(rate) = options
        .rate_limit
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        cmd.arg("--limit-rate").arg(rate);
    }
    if options.embed_subtitles {
        cmd.arg("--embed-subs");
    }
    if options.embed_thumbnail {
        cmd.arg("--embed-thumbnail");
    }

    if let Some(ffmpeg) = config.ffmpeg.as_ref() {
        if let Some(dir) = ffmpeg.parent() {
            cmd.arg("--ffmpeg-location").arg(dir);
        }
    }

    cmd.arg(&url);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);
    // Không cho yt-dlp.exe mở cửa sổ console đè lên app trong lúc tải.
    crate::proc::hide_console_async(&mut cmd);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some(format!("Không chạy được yt-dlp: {e}"));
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
        ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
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
                let mut chunk: Vec<u8> = Vec::new();
                loop {
                    chunk.clear();
                    let read = reader.read_until(b'\n', &mut chunk).await.unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    if let Ok(mut b) = buf.lock() {
                        b.push_str(&String::from_utf8_lossy(&chunk));
                        if b.len() > 64_000 {
                            let cut = b.len() - 32_000;
                            b.drain(..cut);
                        }
                    }
                }
            }
        })
    };

    // Đọc stdout: tiến trình + trạng thái (xem chú thích ở phần đọc stderr).
    if let Some(stdout) = stdout {
        let mut reader = BufReader::new(stdout);
        let mut chunk: Vec<u8> = Vec::new();
        loop {
            chunk.clear();
            let read = reader.read_until(b'\n', &mut chunk).await.unwrap_or(0);
            if read == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&chunk);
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

    let _ = stderr_task.await;

    // Lấy exit code (child vẫn nằm trong map).
    let mut exit_ok = false;
    for _ in 0..40 {
        let status = {
            let mut map = match ctx.children.lock() {
                Ok(m) => m,
                Err(_) => return,
            };
            match map.get_mut(&id) {
                Some(child) => child.try_wait().ok().flatten(),
                None => None,
            }
        };
        match status {
            Some(st) => {
                exit_ok = st.success();
                break;
            }
            None => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
        }
    }
    if let Ok(mut map) = ctx.children.lock() {
        map.remove(&id);
    }

    if ctx.is_cancelled(&id) {
        ctx.patch(&id, |j| j.status = JobStatus::Cancelled);
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
        return;
    }

    if !exit_ok {
        let stderr_text = stderr_buf.lock().map(|s| s.clone()).unwrap_or_default();
        let message = if stderr_text.trim().is_empty() {
            "Tải thất bại".to_string()
        } else if stderr_text.to_lowercase().contains("ffmpeg")
            && (stderr_text.to_lowercase().contains("not found")
                || stderr_text.to_lowercase().contains("not installed"))
        {
            "Cần ffmpeg để ghép video hoặc chuyển MP3 — hãy cài ffmpeg trong phần Cài đặt".to_string()
        } else {
            friendly_error(&stderr_text)
        };
        ctx.patch(&id, |j| {
            j.status = JobStatus::Error;
            j.error = Some(message);
        });
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
        return;
    }

    // Tìm file kết quả trong thư mục làm việc.
    let produced = match find_produced_file(&tmp_dir, mode).await {
        Produced::File(p) => p,
        Produced::OnlyFragments => {
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some(
                    "Video và âm thanh chưa được ghép — cần ffmpeg. Hãy cài ffmpeg trong phần Cài đặt."
                        .to_string(),
                );
            });
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            return;
        }
        Produced::Empty => {
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some("Tải xong nhưng không tìm thấy file kết quả".into());
            });
            let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
            return;
        }
    };

    let ext = produced
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_else(|| "mp4".into());

    // Tên file cuối cùng: giữ đúng tên yt-dlp đã tạo (mẫu tên kèm `[id]` của
    // video), chỉ làm sạch ký tự không hợp lệ cho Windows. Giới hạn 150 ký tự
    // để phần `[id]` ở cuối không bị cắt mất.
    let stem = produced
        .file_stem()
        .map(|s| paths::sanitize_filename_limit(&s.to_string_lossy(), 150))
        .unwrap_or_default();
    let file_name = if stem.is_empty() {
        let title_stem = paths::sanitize_filename(&title);
        if title_stem.is_empty() {
            format!("video.{ext}")
        } else {
            format!("{title_stem}.{ext}")
        }
    } else {
        format!("{stem}.{ext}")
    };

    let output_dir = config.output_dir;
    if let Err(e) = tokio::fs::create_dir_all(&output_dir).await {
        ctx.patch(&id, |j| {
            j.status = JobStatus::Error;
            j.error = Some(format!("Không tạo được thư mục lưu: {e}"));
        });
        return;
    }
    let dest = paths::unique_path(&output_dir, &file_name);

    if tokio::fs::rename(&produced, &dest).await.is_err() {
        // Khác ổ đĩa → sao chép.
        if let Err(e) = tokio::fs::copy(&produced, &dest).await {
            ctx.patch(&id, |j| {
                j.status = JobStatus::Error;
                j.error = Some(format!("Không lưu được file: {e}"));
            });
            return;
        }
        let _ = tokio::fs::remove_file(&produced).await;
    }

    ctx.patch(&id, |j| {
        j.status = JobStatus::Done;
        j.percent = 100.0;
        j.filename = Some(dest.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
        j.path = Some(dest);
    });

    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
}

/// Kết quả tìm file sau khi tải xong.
#[derive(Debug)]
enum Produced {
    /// File kết quả cuối cùng (đã ghép nếu có).
    File(PathBuf),
    /// Chỉ còn các file mảnh (video/âm thanh riêng) — cần ffmpeg để ghép.
    OnlyFragments,
    /// Không tìm thấy file nào.
    Empty,
}

async fn find_produced_file(dir: &Path, mode: FormatMode) -> Produced {
    let preferred: &[&str] = match mode {
        FormatMode::Audio => &["mp3", "m4a", "opus", "weba", "ogg"],
        FormatMode::Video => &["mp4", "mkv", "webm", "mov", "avi"],
    };

    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(_) => return Produced::Empty,
    };

    let mut files: Vec<PathBuf> = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if path.is_file() {
            if let Ok(meta) = tokio::fs::metadata(&path).await {
                if meta.len() > 0 {
                    files.push(path);
                }
            }
        }
    }

    let final_files: Vec<&PathBuf> = files.iter().filter(|p| !is_fragment(p)).collect();

    for ext in preferred {
        if let Some(found) = final_files.iter().find(|p| {
            p.extension()
                .map(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
                .unwrap_or(false)
        }) {
            return Produced::File((*found).clone());
        }
    }

    if let Some(found) = final_files.first() {
        return Produced::File((*found).clone());
    }

    // Chỉ còn file mảnh (video và âm thanh tách rời): cần ffmpeg để ghép.
    if !files.is_empty() {
        Produced::OnlyFragments
    } else {
        Produced::Empty
    }
}

/// File trung gian của yt-dlp không phải kết quả cuối.
///
/// yt-dlp đặt tên file mảnh theo dạng "ten.f140.mp4" (YouTube) hoặc
/// "ten.f1600692025428656v.mp4" (Facebook, id có chữ cái ở cuối).
fn is_fragment(path: &Path) -> bool {
    path.file_stem()
        .map(|s| {
            s.to_string_lossy().split('.').any(|part| {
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
        })
        .unwrap_or(false)
}

/// Áp dụng một dòng tiến trình (`__DL__|...`) vào job.
///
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

    let new_stream = match downloaded {
        Some(d) => d < job.stream_downloaded && job.stream_downloaded > 0,
        None => false,
    };
    if new_stream {
        job.done_bytes = job.done_bytes.saturating_add(job.stream_downloaded);
        job.done_total = job.done_total.saturating_add(job.stream_total);
        job.stream_index = job.stream_index.saturating_add(1);
        job.stream_downloaded = 0;
        job.stream_total = 0;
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
pub fn copy_to(source: &Path, dest: &Path) -> Result<()> {
    std::fs::copy(source, dest)
        .map(|_| ())
        .map_err(|e| anyhow::anyhow!("Không lưu được file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(mode: FormatMode) -> Job {
        Job {
            id: "j1".into(),
            url: "https://example.com".into(),
            title: "t".into(),
            mode,
            format_id: None,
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
        // Mẫu mặc định phải cắt tiêu đề và kèm id để tên file không trùng.
        assert_eq!(DEFAULT_FILENAME_TEMPLATE, "%(title).100B [%(id)s].%(ext)s");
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
    }

    #[tokio::test]
    async fn produced_file_ignores_fragments() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-produced-test");
        let _ = std::fs::create_dir_all(&dir);
        // Chỉ có file mảnh → cần ffmpeg để ghép.
        std::fs::write(dir.join("video.f1600692025428656v.mp4"), b"x").unwrap();
        assert!(matches!(
            find_produced_file(&dir, FormatMode::Video).await,
            Produced::OnlyFragments
        ));

        // Có file ghép → dùng file đó.
        std::fs::write(dir.join("video [123].mp4"), b"y").unwrap();
        match find_produced_file(&dir, FormatMode::Video).await {
            Produced::File(p) => assert!(p.ends_with("video [123].mp4")),
            other => panic!("kỳ vọng file kết quả, có {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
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
    fn audio_mode_is_always_audio_stream() {
        let j = job(FormatMode::Audio);
        assert_eq!(j.stream_label(), "Đang tải âm thanh");
    }

    #[test]
    fn queued_jobs_are_reported_as_waiting() {
        let j = JobStatus::Queued;
        assert_eq!(j.label(), "Đang chờ");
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
            let manager = JobManager::new_current(ToolConfig {
                // Đường dẫn không tồn tại → mỗi job sẽ báo lỗi ngay.
                ytdlp: PathBuf::from("khong-ton-tai-yt-dlp"),
                ffmpeg: None,
                output_dir: paths::tmp_dir().join("selftest-output"),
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

            for _ in 0..400 {
                let done = ids
                    .iter()
                    .filter(|id| {
                        manager
                            .find(id)
                            .map(|j| {
                                matches!(
                                    j.status,
                                    JobStatus::Error | JobStatus::Done | JobStatus::Cancelled
                                )
                            })
                            .unwrap_or(false)
                    })
                    .count();
                if done == ids.len() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }

            for id in &ids {
                let job = manager.find(id).expect("job không còn tồn tại");
                assert_eq!(
                    job.status,
                    JobStatus::Error,
                    "job {id} chưa được chạy xong: {:?}",
                    job.status
                );
            }
        });
    }
}