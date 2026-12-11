//! Giao diện người dùng (egui): nhập URL, xem thẻ video, tải về, quản lý file
//! đã tải, cài đặt công cụ.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use egui::{Color32, Rect, RichText, Stroke, Vec2, pos2};
use tokio::task::JoinSet;

use crate::download::{DownloadOptions, FormatMode, JobManager, JobStatus, ToolConfig};
use crate::history::{self, DownloadedItem, History};
use crate::settings::{
    AudioFormat, CookieSource, JsRuntimeChoice, Mp3Quality, PlaylistMode, Settings,
    SponsorBlockMode, ThemeMode, UiScale, UpdateChannel, VideoCodec,
};
use crate::{clipboard, ffmpeg, info, jsruntime, paths, ytdlp};

const SIZE_SECONDARY: f32 = 12.5;
/// Kích thước ảnh thumbnail trên thẻ video.
const THUMB_SIZE: Vec2 = Vec2::new(120.0, 80.0);
/// Bề rộng tối đa của cột nội dung.
const MAX_CONTENT_WIDTH: f32 = 760.0;
/// Chu kỳ yêu cầu vẽ lại giao diện (250 ms) để tiến trình tải tự cập nhật.
const REPAINT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);
/// Số video lấy thông tin song song.
const FETCH_CONCURRENCY: usize = 4;
/// Số ảnh thumbnail giữ trong bộ nhớ đệm (mỗi ảnh tối đa 5 MB).
const MAX_THUMB_CACHE_ENTRIES: usize = 500;
/// Trần dung lượng cho bộ đệm thumbnail: đếm theo byte, không chỉ số ảnh,
/// để 500 ảnh lớn không phình thành hàng GB RAM.
const MAX_THUMB_CACHE_BYTES: usize = 128 * 1024 * 1024;
/// URL thumbnail lỗi chỉ bị chặn thử lại trong khoảng này (mạng rớt thoáng qua không chặn vĩnh viễn).
const THUMB_FAILURE_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(60);
/// Kết quả `is_file` của dòng lịch sử được giữ trong khoảng này thay vì chạm đĩa mỗi khung hình.
const HISTORY_EXISTS_TTL: std::time::Duration = std::time::Duration::from_secs(10);
/// Số video trong playlist được lấy thông tin chi tiết trong một đợt.
/// Kênh lớn có hàng nghìn video: không dò từng video (mỗi lần gọi yt-dlp
/// tốn hàng giây), phần vượt sẽ báo lỗi rõ ràng thay vì treo đợt lấy tin.
const MAX_INFO_PROBES: usize = 500;
/// Trần số URL dò trong một đợt lấy thông tin (dán/import không giới hạn
/// sẽ tạo hàng nghìn thẻ và dò hàng giờ).
const MAX_PENDING_URLS: usize = 1000;
/// Trần tổng số thẻ trong phiên: thẻ đã tải xong (đã vào lịch sử) tự dọn bớt
/// thẻ cũ nhất khi vượt trần, giữ danh sách/công việc không phình vô hạn.
const MAX_TOTAL_CARDS: usize = 2000;
/// File danh sách URL quá cỡ này thì từ chối đọc (tránh treo UI khi đọc file lớn).
const MAX_IMPORT_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Thời lượng hiệu ứng chuẩn của egui (mở/đóng mục, trượt panel Cài đặt).
const MOTION_TIME: f32 = 0.25;
/// Khoảng thẻ video trượt lên khi mới xuất hiện (px). Không vượt khoảng cách
/// giữa hai thẻ (6 px) để thẻ bên dưới không bị xô lệch.
const CARD_RISE: f32 = 6.0;
/// Bề rộng cố định của panel Cài đặt.
const SETTINGS_WIDTH: f32 = 320.0;
/// Kéo mép panel bên vào trong ít nhất chừng này mới đóng panel.
const PANEL_CLOSE_DRAG: f32 = 32.0;
/// Chiều cao hàng nội dung của thanh trên.
const TOP_BAR_HEIGHT: f32 = 40.0;
/// Chiều cao hàng tiêu đề của hai panel bên (bằng cỡ nút ✕).
const PANEL_HEADER_HEIGHT: f32 = 26.0;
/// Chiều cao nút nhỏ hình viên thuốc.
const PILL_HEIGHT: f32 = 26.0;
/// Bề rộng cố định của panel "Đã tải".
const HISTORY_WIDTH: f32 = 280.0;
/// Cửa sổ hẹp hơn mức này không đủ chỗ cho cả hai panel bên cạnh cột giữa.
const TWO_PANELS_MIN_WINDOW: f32 = 980.0;
/// Chiều cao một mục trong panel "Đã tải" (cố định để chỉ vẽ phần đang thấy).
const HISTORY_ROW_HEIGHT: f32 = 102.0;
/// Kích thước ảnh thumbnail trong panel "Đã tải".
const HISTORY_THUMB_SIZE: Vec2 = Vec2::new(66.0, 44.0);
/// Bo góc khung nhập liệu liền khối (ô gõ + dải nút đáy).
const INPUT_BOX_RADIUS: f32 = 10.0;
/// Khoảng đệm ngang bên trong khung nhập liệu.
const INPUT_BOX_PAD_X: f32 = 12.0;
/// Khoảng đệm phía trên khung nhập liệu.
const INPUT_BOX_PAD_TOP: f32 = 10.0;
/// Chiều cao dải nút đáy (Dán link · Nhập file .txt · Xoá hết).
const INPUT_FOOTER_H: f32 = 38.0;
/// Khoảng trống giữa thẻ video và thanh cuộn của danh sách.
const SCROLL_GAP: f32 = 8.0;
/// Rãnh chứa thanh cuộn nằm bên phải cột nội dung (khoảng trống + thanh 8 px),
/// để thẻ luôn rộng bằng ô nhập dù có thanh cuộn hay không.
const SCROLL_GUTTER: f32 = SCROLL_GAP + 8.0;

// ----------------------------------------------------------------------
// Hiệu ứng chuyển động
// ----------------------------------------------------------------------
//
// Mọi hiệu ứng đều dựa vào `Style::animation_time`: khi người dùng bật "Giảm
// hiệu ứng chuyển động", giá trị này được đặt về 0 (xem `apply_motion`) nên các
// hàm dưới đây trả về trạng thái cuối ngay lập tức, không cần truyền cờ riêng.

fn motion_enabled(ui: &egui::Ui) -> bool {
    ui.style().animation_time > 0.0
}

/// Thời lượng thực tế của một hiệu ứng: `seconds`, hoặc 0 nếu đã giảm hiệu ứng.
fn motion_time(ui: &egui::Ui, seconds: f32) -> f32 {
    if motion_enabled(ui) {
        seconds
    } else {
        0.0
    }
}

/// Tiến trình "xuất hiện" (0 → 1, đã làm mượt) của một phần tử, tính từ lần
/// đầu tiên phần tử có `id` này được vẽ. Dùng cho hiệu ứng mờ dần khi hiện ra.
fn appear_progress(ui: &egui::Ui, id: egui::Id, seconds: f32) -> f32 {
    let now = ui.input(|i| i.time);
    // Luôn ghi lại thời điểm xuất hiện, kể cả khi đang tắt hiệu ứng, để bật lại
    // hiệu ứng không làm các phần tử cũ mờ dần lại từ đầu.
    let start = ui
        .ctx()
        .data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    let duration = motion_time(ui, seconds);
    if duration <= 0.0 {
        return 1.0;
    }
    let t = (((now - start) as f32) / duration).clamp(0.0, 1.0);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    egui::emath::easing::cubic_out(t)
}

/// Mức "đang rê chuột" (0 → 1) chuyển dần, dùng để đổi màu mượt khi hover.
fn hover_progress(ui: &egui::Ui, resp: &egui::Response) -> f32 {
    ui.ctx().animate_bool_with_time(
        resp.id.with("hover_anim"),
        resp.hovered() || resp.has_focus(),
        motion_time(ui, 0.12),
    )
}

/// Vòng xoay chờ — ẩn khi đã giảm hiệu ứng (luôn có chữ trạng thái đi kèm).
fn spinner(ui: &mut egui::Ui) {
    if motion_enabled(ui) {
        ui.spinner();
    }
}

fn apply_motion(style: &mut egui::Style, reduce: bool) {
    style.animation_time = if reduce { 0.0 } else { MOTION_TIME };
    style.scroll_animation = if reduce {
        egui::style::ScrollAnimation::none()
    } else {
        egui::style::ScrollAnimation::default()
    };
    // Con trỏ nhấp nháy trong ô nhập cũng là chuyển động.
    style.visuals.text_cursor.blink = !reduce;
}

/// Cache thumbnail kèm thứ tự dùng gần nhất: ảnh đang hiện được chạm tới
/// khi vẽ nên không bị trim đá ra trước ảnh ít dùng hơn.
#[derive(Default)]
struct ThumbCacheInner {
    map: HashMap<String, Arc<[u8]>>,
    /// Đầu hàng đợi là ảnh dùng ít gần nhất.
    order: VecDeque<String>,
}

impl ThumbCacheInner {
    fn len(&self) -> usize {
        self.map.len()
    }

    fn contains_key(&self, url: &str) -> bool {
        self.map.contains_key(url)
    }

    fn get_touch(&mut self, url: &str) -> Option<Arc<[u8]>> {
        let bytes = self.map.get(url)?.clone();
        if let Some(pos) = self.order.iter().position(|u| u == url) {
            self.order.remove(pos);
        }
        self.order.push_back(url.to_string());
        Some(bytes)
    }

    fn insert(&mut self, url: String, bytes: Arc<[u8]>) {
        if self.map.contains_key(&url) {
            if let Some(pos) = self.order.iter().position(|u| *u == url) {
                self.order.remove(pos);
            }
        }
        self.order.push_back(url.clone());
        self.map.insert(url, bytes);
    }

    fn remove(&mut self, url: &str) {
        self.order.retain(|u| u != url);
        self.map.remove(url);
    }
}

type ThumbCache = Arc<Mutex<ThumbCacheInner>>;

/// Bảng màu của giao diện (sáng hoặc tối).
#[derive(Clone, Copy)]
struct Palette {
    accent: Color32,
    accent_soft: Color32,
    bg: Color32,
    card_bg: Color32,
    border: Color32,
    error_border: Color32,
    muted: Color32,
    fg: Color32,
    success: Color32,
    error: Color32,
    chip_bg: Color32,
    chip_fg: Color32,
    chip_selected_bg: Color32,
    chip_selected_fg: Color32,
    chip_border: Color32,
    chip_selected_border: Color32,
    shadow: Color32,
    /// Nền ô nhập liệu.
    input_bg: Color32,
    /// Nền dải nút đáy của khung nhập liệu (tách nhẹ khỏi vùng gõ).
    footer_bg: Color32,
    /// Nền nhạt cho trạng thái thành công / lỗi.
    success_soft: Color32,
    error_soft: Color32,
    /// Nền/chữ "đậm" (mục đang chọn của MP4/MP3).
    strong_bg: Color32,
    strong_fg: Color32,
    /// Chữ gợi ý (placeholder) trong ô nhập — mờ hơn hẳn chữ thật.
    placeholder: Color32,
}

/// Họ font đậm (đã đăng ký trong `App::new`).
fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name("bold".into())
}

/// Chữ đậm thật (dùng font DejaVu Sans Bold).
trait BoldFont {
    fn bold_font(self) -> RichText;
}

impl BoldFont for RichText {
    fn bold_font(self) -> RichText {
        self.family(bold_family())
    }
}

impl Palette {
    fn light() -> Self {
        Self {
            accent: Color32::from_rgb(232, 93, 42),
            accent_soft: Color32::from_rgb(253, 228, 213),
            bg: Color32::from_rgb(244, 241, 235),
            card_bg: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(226, 222, 214),
            error_border: Color32::from_rgb(240, 214, 214),
            // Tương phản ~5.3:1 trên nền sáng.
            muted: Color32::from_rgb(98, 96, 91),
            fg: Color32::from_rgb(58, 58, 56),
            success: Color32::from_rgb(45, 138, 78),
            error: Color32::from_rgb(196, 61, 61),
            chip_bg: Color32::from_rgb(246, 244, 239),
            chip_fg: Color32::from_rgb(98, 96, 91),
            chip_selected_bg: Color32::from_rgb(253, 228, 213),
            chip_selected_fg: Color32::from_rgb(176, 62, 18),
            chip_border: Color32::from_rgb(226, 222, 214),
            chip_selected_border: Color32::from_rgb(232, 93, 42),
            shadow: Color32::from_black_alpha(16),
            input_bg: Color32::from_rgb(255, 255, 255),
            footer_bg: Color32::from_rgb(247, 245, 240),
            success_soft: Color32::from_rgb(228, 244, 234),
            error_soft: Color32::from_rgb(252, 233, 233),
            strong_bg: Color32::from_rgb(58, 58, 56),
            strong_fg: Color32::WHITE,
            placeholder: Color32::from_rgb(180, 176, 168),
        }
    }

    fn dark() -> Self {
        Self {
            accent: Color32::from_rgb(240, 122, 72),
            accent_soft: Color32::from_rgb(66, 42, 30),
            bg: Color32::from_rgb(28, 28, 31),
            card_bg: Color32::from_rgb(39, 39, 43),
            border: Color32::from_rgb(62, 62, 69),
            error_border: Color32::from_rgb(104, 56, 56),
            muted: Color32::from_rgb(156, 156, 164),
            fg: Color32::from_rgb(236, 236, 239),
            success: Color32::from_rgb(96, 194, 128),
            error: Color32::from_rgb(236, 116, 116),
            chip_bg: Color32::from_rgb(52, 52, 58),
            chip_fg: Color32::from_rgb(156, 156, 164),
            chip_selected_bg: Color32::from_rgb(66, 42, 30),
            chip_selected_fg: Color32::from_rgb(255, 178, 132),
            chip_border: Color32::from_rgb(62, 62, 69),
            chip_selected_border: Color32::from_rgb(240, 122, 72),
            shadow: Color32::from_black_alpha(90),
            input_bg: Color32::from_rgb(31, 31, 34),
            footer_bg: Color32::from_rgb(37, 37, 42),
            success_soft: Color32::from_rgb(30, 56, 40),
            error_soft: Color32::from_rgb(66, 36, 36),
            strong_bg: Color32::from_rgb(232, 232, 236),
            strong_fg: Color32::from_rgb(28, 28, 31),
            placeholder: Color32::from_rgb(104, 104, 112),
        }
    }
}

/// Thông báo nhỏ hiển thị dưới thanh điều khiển (dùng chung giữa UI và task nền).
///
/// Mỗi lần đặt thông báo có một số thứ tự riêng để hiệu ứng hiện ra chạy lại,
/// kể cả khi nội dung trùng với thông báo trước.
#[derive(Clone, Default)]
struct Notice(Arc<Mutex<Option<(String, bool, u64)>>>);

impl Notice {
    fn set(&self, text: impl Into<String>, is_error: bool) {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut n) = self.0.lock() {
            *n = Some((text.into(), is_error, seq));
        }
    }

    fn clear(&self) {
        if let Ok(mut n) = self.0.lock() {
            *n = None;
        }
    }

    fn get(&self) -> Option<(String, bool, u64)> {
        self.0.lock().ok().and_then(|n| n.clone())
    }
}

#[derive(Clone, PartialEq)]
enum CardState {
    Loading,
    Ready,
    InfoError(String),
}

#[derive(Clone)]
struct Card {
    /// Mã riêng của thẻ (không trùng kể cả khi thêm lại cùng URL) — dùng làm
    /// khoá cho hiệu ứng xuất hiện.
    uid: u64,
    url: String,
    title: String,
    thumbnail: String,
    duration: Option<f64>,
    uploader: String,
    formats: Vec<info::FormatOption>,
    selected: Option<String>,
    state: CardState,
    job: Option<String>,
    /// Chế độ (video / âm thanh) lúc bấm tải.
    job_mode: FormatMode,
    /// Được tick trong danh sách playlist hay không.
    chosen: bool,
    /// File đã tải xong và đã ghi vào "Đã tải". Thẻ vẫn ở lại để người dùng
    /// kịp bấm "Mở thư mục" / "Lưu thành…".
    saved: bool,
    /// Link thuộc một playlist nhưng chỉ lấy một video: hỏi có lấy cả không.
    offer_playlist: bool,
}

impl Card {
    fn new(url: String) -> Self {
        static NEXT_UID: AtomicU64 = AtomicU64::new(1);
        Self {
            uid: NEXT_UID.fetch_add(1, Ordering::Relaxed),
            url,
            title: String::new(),
            thumbnail: String::new(),
            duration: None,
            uploader: String::new(),
            formats: Vec::new(),
            selected: None,
            state: CardState::Loading,
            job: None,
            job_mode: FormatMode::Video,
            chosen: true,
            saved: false,
            offer_playlist: false,
        }
    }
}

/// Ảnh chụp nhẹ của một job cho mỗi frame: không clone `DownloadOptions` như `Job` đầy đủ.
#[derive(Clone)]
struct JobView {
    status: JobStatus,
    percent: f32,
    downloaded: u64,
    total: u64,
    speed: f64,
    eta: u64,
    error: Option<String>,
    filename: Option<String>,
    path: Option<PathBuf>,
    phase_label: &'static str,
}

impl From<&crate::download::Job> for JobView {
    fn from(j: &crate::download::Job) -> Self {
        Self {
            status: j.status,
            percent: j.percent,
            downloaded: j.downloaded,
            total: j.total,
            speed: j.speed,
            eta: j.eta,
            error: j.error.clone(),
            filename: j.filename.clone(),
            path: j.path.clone(),
            phase_label: if j.status == JobStatus::Downloading {
                j.stream_label()
            } else {
                j.status.label()
            },
        }
    }
}

/// Thao tác trên một mục của panel "Đã tải".
enum HistoryAction {
    Open(PathBuf),
    Reveal(PathBuf),
    SaveAs(PathBuf, String),
    Redownload(String),
    Remove(PathBuf),
}

/// Các hành động thu thập trong lúc vẽ danh sách thẻ, áp dụng sau khi vẽ xong
/// (tránh khoá lồng nhau). Thao tác theo thẻ dùng `uid` chứ không dùng vị trí:
/// task nền có thể splice danh sách giữa khung hình làm lệch mọi index.
#[derive(Default)]
struct CardActions {
    select: Option<(u64, String)>,
    toggle_chosen: Option<u64>,
    start: Option<(String, String, Option<String>)>,
    cancel: Option<String>,
    reveal: Option<PathBuf>,
    save_as: Option<(PathBuf, String)>,
    remove: Option<u64>,
    retry_fetch: Option<String>,
    /// Bỏ trạng thái "đã xong" để chọn lại chất lượng / định dạng.
    reset: Option<String>,
    /// Thôi chờ ffmpeg cho URL này.
    unqueue: Option<String>,
    expand_playlist: Option<String>,
    dismiss_playlist: Option<String>,
}

#[derive(Clone)]
enum ToolStatus {
    Unknown,
    Missing,
    Ready,
    Working(u64, u64),
    Failed(String),
}

#[derive(Clone, PartialEq)]
enum UpdateCheck {
    Idle,
    Checking,
    UpToDate,
    /// Có bản mới (số phiên bản).
    Available(String),
    Failed(String),
}

/// Công cụ nào (dùng khi chuyển tiếp tiến trình tải).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Ytdlp,
    Ffmpeg,
    /// JavaScript runtime cho yt-dlp (Deno/Node).
    Js,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Ytdlp => "yt-dlp",
            Tool::Ffmpeg => "ffmpeg",
            Tool::Js => "JavaScript runtime",
        }
    }

    /// Nhắc nhở khi công cụ chưa cài.
    fn missing_hint(self) -> &'static str {
        match self {
            Tool::Ytdlp => "Chưa cài. Cần để tải video",
            Tool::Ffmpeg => "Chưa cài. Cần cho ghép video và chuyển âm thanh",
            Tool::Js => "Chưa có. YouTube cần Deno để tải đủ định dạng",
        }
    }

    async fn latest_version(self, channel: UpdateChannel) -> anyhow::Result<String> {
        match self {
            Tool::Ytdlp => ytdlp::latest_version(channel).await,
            Tool::Ffmpeg => ffmpeg::latest_version().await,
            Tool::Js => jsruntime::latest_version().await,
        }
    }

    /// Cài công cụ, trả về phiên bản sau khi cài (ffmpeg trả chuỗi rỗng).
    async fn install(
        self,
        channel: UpdateChannel,
        progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
    ) -> anyhow::Result<String> {
        match self {
            Tool::Ytdlp => ytdlp::install_latest(channel, progress).await,
            Tool::Ffmpeg => ffmpeg::install_latest(progress).await.map(|_| String::new()),
            Tool::Js => jsruntime::install_deno(progress).await,
        }
    }
}

/// Các trường trạng thái của một công cụ — gom lại để không phải rải `match tool`.
struct ToolParts<'a> {
    path: &'a mut Option<PathBuf>,
    version: &'a mut Option<String>,
    status: &'a mut ToolStatus,
    update: &'a mut UpdateCheck,
}

fn tool_parts<'a>(state: &'a mut ToolState, tool: Tool) -> ToolParts<'a> {
    match tool {
        Tool::Ytdlp => ToolParts {
            path: &mut state.ytdlp_path,
            version: &mut state.ytdlp_version,
            status: &mut state.ytdlp_status,
            update: &mut state.ytdlp_update,
        },
        Tool::Ffmpeg => ToolParts {
            path: &mut state.ffmpeg_path,
            version: &mut state.ffmpeg_version,
            status: &mut state.ffmpeg_status,
            update: &mut state.ffmpeg_update,
        },
        Tool::Js => ToolParts {
            path: &mut state.js_path,
            version: &mut state.js_version,
            status: &mut state.js_status,
            update: &mut state.js_update,
        },
    }
}

/// Người dùng đã đặt đường dẫn riêng cho công cụ này chưa? Khi đã đặt, app
/// không được cài/cập nhật bản quản lý: khởi động sau sẽ ưu tiên đường dẫn
/// riêng nên bản quản lý vừa cài sẽ không bao giờ được dùng.
fn has_custom_tool_path(
    tool: Tool,
    ytdlp_path: &Option<String>,
    ffmpeg_path: &Option<String>,
) -> bool {
    let raw = match tool {
        Tool::Ytdlp => ytdlp_path,
        Tool::Ffmpeg => ffmpeg_path,
        Tool::Js => return false,
    };
    Settings::trimmed(raw).is_some()
}

struct ToolState {
    ytdlp_path: Option<PathBuf>,
    ytdlp_version: Option<String>,
    ytdlp_status: ToolStatus,
    ytdlp_update: UpdateCheck,
    /// Thế hệ dò yt-dlp/ffmpeg: probe cũ về trễ không được đè đường dẫn mới
    /// (exe treo tới timeout 15 giây, người dùng đã sửa đường dẫn trong lúc chờ).
    ytdlp_gen: u64,
    ffmpeg_path: Option<PathBuf>,
    ffmpeg_version: Option<String>,
    ffmpeg_status: ToolStatus,
    ffmpeg_update: UpdateCheck,
    ffmpeg_gen: u64,
    /// JS runtime đang dùng cho yt-dlp.
    js_path: Option<PathBuf>,
    js_kind: Option<jsruntime::JsRuntimeKind>,
    js_version: Option<String>,
    js_status: ToolStatus,
    js_update: UpdateCheck,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            ytdlp_path: None,
            ytdlp_version: None,
            ytdlp_status: ToolStatus::Unknown,
            ytdlp_update: UpdateCheck::Idle,
            ytdlp_gen: 0,
            ffmpeg_path: None,
            ffmpeg_version: None,
            ffmpeg_status: ToolStatus::Unknown,
            ffmpeg_update: UpdateCheck::Idle,
            ffmpeg_gen: 0,
            js_path: None,
            js_kind: None,
            js_version: None,
            js_status: ToolStatus::Unknown,
            js_update: UpdateCheck::Idle,
        }
    }
}

pub struct App {
    rt: Arc<tokio::runtime::Runtime>,
    client: reqwest::Client,
    settings: Settings,
    /// Đọc settings lỗi → không ghi đè file thật cho tới lần mở lại sau.
    settings_readonly: bool,
    output_dir: PathBuf,
    url_input: String,
    mode: FormatMode,
    cards: Arc<Mutex<Vec<Arc<Card>>>>,
    tools: Arc<Mutex<ToolState>>,
    thumbs: ThumbCache,
    manager: Arc<JobManager>,
    show_settings: bool,
    fetching: Arc<AtomicBool>,
    /// Huỷ đợt lấy thông tin đang chạy (xoá danh sách khi đang lấy).
    fetch_cancel: Arc<AtomicBool>,
    notice: Notice,
    ctx_menu_open: bool,
    /// Vị trí mở menu ngữ cảnh (toạ độ toàn màn hình).
    ctx_menu_pos: egui::Pos2,
    /// Nội dung ô nhập ở lần vẽ trước — dùng phát hiện thao tác dán.
    last_url_input: String,
    /// Cần tự lấy thông tin (dán link, bấm nút, Ctrl+Enter).
    pending_fetch: bool,
    /// Chế độ giao diện người dùng chọn (Sáng / Tối / Theo hệ thống).
    theme: ThemeMode,
    /// Giao diện đang thực sự hiển thị (đã quy đổi "Theo hệ thống").
    effective_theme: egui::Theme,
    /// Khoảng cần chọn trong danh sách, ví dụ "2-5".
    range_input: String,
    /// Ô đường dẫn công cụ đã bị sửa nhưng chưa dò lại.
    tool_path_dirty: bool,
    /// Đã tự mở nhóm "Công cụ & cập nhật" khi thiếu công cụ (chỉ mở một lần).
    tools_auto_opened: bool,
    /// Giữ khoá thư mục tạm của phiên này — bản app khác sẽ không xoá file
    /// đang tải của mình.
    _session_lock: Option<paths::SessionLock>,
    /// Đang chờ người dùng xác nhận xoá danh sách.
    clear_confirm: bool,
    /// Các file đã tải xong (panel bên trái).
    history: History,
    history_path: PathBuf,
    /// Nội dung ô tìm trong panel "Đã tải".
    history_search: String,
    /// Đang chờ người dùng xác nhận xoá lịch sử tải.
    history_confirm: bool,
    /// Chiều cao thẻ đã đo lần vẽ trước (theo `Card::uid`) — để bỏ qua
    /// các thẻ ngoài vùng nhìn thay vì dựng toàn bộ danh sách mỗi khung hình.
    card_heights: HashMap<u64, f32>,
    /// Lần lưu danh sách đã tải thất bại gần nhất — thử lại tối đa mỗi giây,
    /// tránh đọc/ghi file mỗi khung hình khi file bị khoá hay đĩa đầy.
    last_finished_failure: Option<std::time::Instant>,
    /// Yêu cầu làm mới định dạng theo codec mới đang chờ đợt lấy thông tin
    /// hiện tại xong (đổi codec nhiều lần thì chỉ giữ yêu cầu mới nhất).
    pending_codec_refresh: Option<(PathBuf, info::FetchOptions)>,
    /// Context để các task nền gọi `forget_image` khi cache thumbnail evict.
    egui_ctx: egui::Context,
    /// URL thumbnail đang tải (chặn spawn trùng/rải rác mỗi frame).
    thumb_inflight: Arc<Mutex<HashSet<String>>>,
    /// URL thumbnail tải lỗi kèm mốc lỗi — không thử lại vô hạn mỗi frame,
    /// nhưng hết `THUMB_FAILURE_COOLDOWN` thì được thử lại.
    thumb_failed: Arc<Mutex<HashMap<String, std::time::Instant>>>,
    /// Kết quả `is_file` gần nhất của từng dòng lịch sử kèm mốc kiểm tra.
    history_exists: Arc<Mutex<HashMap<PathBuf, (bool, std::time::Instant)>>>,
    /// Tăng mỗi lần history thay đổi; khoá của bộ lọc tìm kiếm đã tính.
    history_generation: u64,
    history_filter_cache: Option<(String, u64, Vec<usize>)>,
    /// Mốc phát hiện job Done đầu tiên trong đợt — chờ ngắn để gộp nhiều lượt
    /// hoàn tất gần nhau thành một lần ghi `history.json`.
    finished_pending_since: Option<std::time::Instant>,
    /// Các lượt tải đã bấm nhưng phải chờ có ffmpeg: `(url, chế độ lúc bấm)`.
    /// Có ffmpeg là tự tải tiếp, người dùng không phải bấm lại.
    waiting_ffmpeg: Vec<(String, FormatMode)>,
    /// Cửa sổ có focus ở khung hình trước không (xem `sync_title_bar`).
    title_bar_focused: bool,
}

/// Có cần gửi (lại) theme cho thanh tiêu đề không: chỉ khi cửa sổ thật sự
/// vừa được focus (`Some(true)`) và chưa gửi ở trạng thái này.
fn title_bar_theme_due(focused: Option<bool>, synced_for_focus: bool) -> bool {
    focused == Some(true) && !synced_for_focus
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Arc<tokio::runtime::Runtime>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let _ = paths::ensure_dirs();
        // Chỉ một bản GUI được chạy: hai bản cùng lúc tranh nhau file tạm
        // cài công cụ (`yt-dlp.exe.new`) và file tạm lưu cài đặt.
        let session_lock = match paths::SessionLock::start() {
            Ok(lock) => lock,
            Err(_) => {
                let _ = rfd::MessageDialog::new()
                    .set_title(paths::APP_TITLE)
                    .set_description(
                        "Ứng dụng có vẻ đang chạy (hoặc thư mục tạm không dùng được). \
                         Hãy dùng cửa sổ đang mở thay vì mở thêm bản nữa.",
                    )
                    .show();
                std::process::exit(0);
            }
        };
        let session_lock = Some(session_lock);
        // Dọn thư mục tạm của các phiên đã chết ở nền: phiên trước tắt đột ngột
        // giữa lúc tải dở có thể để lại hàng GB, xoá đồng bộ sẽ treo khởi động.
        rt.spawn_blocking(|| {
            paths::clear_dead_sessions();
            paths::clear_tmp_dir();
        });

        // Font mặc định của egui không có dấu tiếng Việt → nhúng DejaVu Sans.
        let mut fonts = egui::FontDefinitions::default();
        let tweak = egui::FontTweak {
            scale: 1.0,
            ..egui::FontTweak::default()
        };
        fonts.font_data.insert(
            "dejavu".to_owned(),
            std::sync::Arc::new(
                egui::FontData::from_static(include_bytes!("../assets/fonts/DejaVuSans.ttf"))
                    .tweak(tweak.clone()),
            ),
        );
        fonts.font_data.insert(
            "dejavu-bold".to_owned(),
            std::sync::Arc::new(
                egui::FontData::from_static(include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf"))
                    .tweak(tweak.clone()),
            ),
        );
        fonts.font_data.insert(
            "dejavu-mono".to_owned(),
            std::sync::Arc::new(
                egui::FontData::from_static(include_bytes!("../assets/fonts/DejaVuSansMono.ttf"))
                    .tweak(tweak),
            ),
        );
        // Inter: font giao diện chính (hỗ trợ đủ dấu tiếng Việt, tỉ lệ cân đối).
        // DejaVu Sans Bold rất rộng và thấp nên chữ đậm trông bị ép dẹp theo chiều
        // dọc; DejaVu chỉ còn làm font dự phòng cho các ký hiệu (↓ ▶ ♪ ⚙ ✓ ✕).
        fonts.font_data.insert(
            "inter".to_owned(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../assets/fonts/Inter-Regular.otf"
            ))),
        );
        fonts.font_data.insert(
            "inter-bold".to_owned(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../assets/fonts/Inter-Bold.otf"
            ))),
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.insert(0, "inter".to_owned());
            family.insert(1, "dejavu".to_owned());
        }
        // Họ font "đậm" riêng: font đậm chỉ làm font dự phòng thì `.strong()`
        // không làm chữ đậm lên, nên đăng ký một họ riêng.
        fonts.families.insert(
            bold_family(),
            vec![
                "inter-bold".to_owned(),
                "dejavu-bold".to_owned(),
                "dejavu".to_owned(),
            ],
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            family.insert(0, "dejavu-mono".to_owned());
        }
        cc.egui_ctx.set_fonts(fonts);

        let notice = Notice::default();
        let (settings, settings_readonly) = match Settings::load() {
            Ok(s) => (s, false),
            Err(e) => {
                notice.set(
                    format!("Không đọc được cài đặt, sẽ không ghi đè: {e}"),
                    true,
                );
                (Settings::default(), true)
            }
        };
        let output_dir = settings.output_dir();
        let theme = settings.theme;

        let manager = Arc::new(JobManager::new(
            rt.clone(),
            ToolConfig {
                ytdlp: ytdlp::find_existing().unwrap_or_else(ytdlp::managed_path),
                ffmpeg: None,
                ytdlp_version: None,
                output_dir: output_dir.clone(),
            },
        ));

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        let history_path = History::file();
        let history = History::load_from(&history_path).unwrap_or_else(|e| {
            notice.set(format!("Không đọc được danh sách đã tải: {e}"), true);
            History::default()
        });

        let mut app = Self {
            rt,
            client,
            settings,
            settings_readonly,
            output_dir,
            url_input: String::new(),
            mode: FormatMode::Video,
            cards: Arc::new(Mutex::new(Vec::new())),
            tools: Arc::new(Mutex::new(ToolState::default())),
            thumbs: Arc::new(Mutex::new(ThumbCacheInner::default())),
            manager,
            show_settings: false,
            fetching: Arc::new(AtomicBool::new(false)),
            fetch_cancel: Arc::new(AtomicBool::new(false)),
            notice,
            ctx_menu_open: false,
            ctx_menu_pos: egui::Pos2::ZERO,
            last_url_input: String::new(),
            pending_fetch: false,
            theme,
            effective_theme: egui::Theme::Light,
            range_input: String::new(),
            tool_path_dirty: false,
            tools_auto_opened: false,
            _session_lock: session_lock,
            clear_confirm: false,
            history,
            history_path,
            history_search: String::new(),
            history_confirm: false,
            card_heights: HashMap::new(),
            last_finished_failure: None,
            pending_codec_refresh: None,
            egui_ctx: cc.egui_ctx.clone(),
            thumb_inflight: Arc::new(Mutex::new(HashSet::new())),
            thumb_failed: Arc::new(Mutex::new(HashMap::new())),
            history_exists: Arc::new(Mutex::new(HashMap::new())),
            history_generation: 0,
            history_filter_cache: None,
            finished_pending_since: None,
            waiting_ffmpeg: Vec::new(),
            title_bar_focused: false,
        };
        app.apply_theme(cc.egui_ctx.clone());
        app.effective_theme = cc.egui_ctx.theme();
        cc.egui_ctx
            .set_zoom_factor(app.settings.ui_scale.zoom_factor());
        app.apply_download_options();
        app.resolve_tools();
        app
    }

    // ------------------------------------------------------------------
    // Giao diện: màu sắc và kiểu
    // ------------------------------------------------------------------

    fn palette(&self) -> Palette {
        match self.effective_theme {
            egui::Theme::Light => Palette::light(),
            egui::Theme::Dark => Palette::dark(),
        }
    }

    fn apply_theme(&self, ctx: egui::Context) {
        ctx.set_theme(match self.theme {
            ThemeMode::Light => egui::ThemePreference::Light,
            ThemeMode::Dark => egui::ThemePreference::Dark,
            ThemeMode::System => egui::ThemePreference::System,
        });
        ctx.style_mut_of(egui::Theme::Light, |s| {
            apply_style(s, &Palette::light());
        });
        ctx.style_mut_of(egui::Theme::Dark, |s| {
            apply_style(s, &Palette::dark());
        });
        let reduce = self.settings.reduce_motion;
        ctx.all_styles_mut(|s| apply_motion(s, reduce));
    }

    /// Gửi lại chế độ sáng/tối cho thanh tiêu đề của cửa sổ.
    ///
    /// egui chỉ gửi một lần, ở khung hình đầu tiên khi cửa sổ còn ẩn: trên
    /// Windows thanh tiêu đề có thể vẫn sáng dù app đang ở nền tối. Gửi lại
    /// khi cửa sổ đã hiện, và mỗi lần cửa sổ được focus lại (Windows có thể trả
    /// thanh tiêu đề về màu hệ thống khi cài đặt hệ thống thay đổi).
    ///
    /// Chỉ gửi khi focus đã được biết (`Some`): lúc khởi động chưa có sự kiện
    /// Focused nên egui báo `None`; mặc định coi như đã focus sẽ gửi lệnh lúc
    /// cửa sổ còn chưa active và mất lượt khi focus thật đến.
    fn sync_title_bar(&mut self, ctx: &egui::Context) {
        if ctx.cumulative_frame_nr() < 2 {
            ctx.request_repaint();
            return;
        }
        let Some(focused) = ctx.input(|i| i.viewport().focused) else {
            return;
        };
        if title_bar_theme_due(Some(focused), self.title_bar_focused) {
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(match self.theme {
                ThemeMode::Light => egui::SystemTheme::Light,
                ThemeMode::Dark => egui::SystemTheme::Dark,
                ThemeMode::System => egui::SystemTheme::SystemDefault,
            }));
        }
        self.title_bar_focused = focused;
    }

    fn set_reduce_motion(&mut self, reduce: bool, ctx: egui::Context) {
        self.settings.reduce_motion = reduce;
        self.save_settings();
        ctx.all_styles_mut(|s| apply_motion(s, reduce));
    }

    fn set_ui_scale(&mut self, scale: UiScale, ctx: egui::Context) {
        self.settings.ui_scale = scale;
        self.save_settings();
        ctx.set_zoom_factor(scale.zoom_factor());
    }

    fn set_theme(&mut self, theme: ThemeMode, ctx: egui::Context) {
        self.theme = theme;
        self.settings.theme = theme;
        self.save_settings();
        self.apply_theme(ctx);
    }

    /// Đồng bộ tuỳ chọn tải xuống từ cấu hình sang bộ quản lý job.
    fn apply_download_options(&self) {
        self.manager.set_options(DownloadOptions {
            mp3_quality: self.settings.mp3_quality,
            audio_format: self.settings.audio_format,
            video_codec: self.settings.video_codec,
            cookie_source: self.settings.cookie_source,
            cookies_file: Settings::trimmed(&self.settings.cookies_file),
            filename_template: Settings::trimmed(&self.settings.filename_template),
            proxy: Settings::trimmed(&self.settings.proxy),
            rate_limit: normalize_rate_limit(Settings::trimmed(&self.settings.rate_limit)),
            embed_subtitles: self.settings.embed_subtitles,
            subtitle_separate: self.settings.subtitle_separate,
            subtitle_auto: self.settings.subtitle_auto,
            subtitle_langs: self.settings.effective_subtitle_langs(),
            convert_subs: Settings::trimmed(&self.settings.convert_subs),
            embed_thumbnail: self.settings.embed_thumbnail,
            embed_metadata: self.settings.embed_metadata,
            embed_chapters: self.settings.embed_chapters,
            sponsorblock: self.settings.sponsorblock,
            sponsorblock_categories: Settings::trimmed(&self.settings.sponsorblock_categories),
            split_chapters: self.settings.split_chapters,
            download_sections: Settings::trimmed(&self.settings.download_sections),
            concurrent_fragments: self.settings.concurrent_fragments,
            download_archive: self.settings.download_archive,
            live_from_start: self.settings.live_from_start,
            wait_for_video: self.settings.wait_for_video,
            sleep_interval: Settings::trimmed(&self.settings.sleep_interval),
            match_filters: Settings::trimmed(&self.settings.match_filters),
            js_runtime_choice: self.settings.js_runtime,
        });
    }

    // ------------------------------------------------------------------
    // Công cụ: yt-dlp / ffmpeg
    // ------------------------------------------------------------------

    /// Tìm yt-dlp và ffmpeg khi mở app.
    ///
    /// yt-dlp đã có thì tự cài bản mới nếu GitHub có. ffmpeg được dò trong một
    /// tác vụ riêng (chỉ mất vài chục mili giây), không phải chờ yt-dlp tải
    /// xong mới biết đã có ffmpeg hay chưa.
    fn resolve_tools(&mut self) {
        // Tự-check yt-dlp tối đa mỗi ngày một lần, tránh hỏi GitHub mỗi lần mở app.
        let now = history::now_secs();
        let check_due = now.saturating_sub(self.settings.last_update_check_at) >= 86_400;
        if check_due {
            self.settings.last_update_check_at = now;
            self.save_settings();
        }
        // --- ffmpeg: tuỳ chọn trong settings.json → bản app quản lý → PATH → tải mới ---
        {
            let auto_install = can_install_ffmpeg(&self.settings.ffmpeg_path);
            let tools = Arc::clone(&self.tools);
            let manager = Arc::clone(&self.manager);
            let custom = self.settings.ffmpeg_path.clone();
            let gen = {
                let mut g = 0;
                if let Ok(mut t) = self.tools.lock() {
                    t.ffmpeg_gen += 1;
                    g = t.ffmpeg_gen;
                }
                g
            };
            self.rt.spawn(async move {
                let ffmpeg = custom
                    .map(PathBuf::from)
                    .filter(|p| p.is_file())
                    .or_else(ffmpeg::find_existing)
                    .or_else(|| paths::find_in_path(ffmpeg::binary_name()));
                let (version, version_err) = match ffmpeg.as_ref() {
                    Some(p) => match ffmpeg::version(p).await {
                        Ok(v) => (Some(v), None),
                        Err(e) => (None, Some(e.to_string())),
                    },
                    None => (None, None),
                };
                let missing = ffmpeg.is_none();
                if let Ok(mut t) = tools.lock() {
                    // Probe cũ về trễ hơn lần dò mới: bỏ qua, lần mới đã ghi.
                    if t.ffmpeg_gen != gen {
                        return;
                    }
                    // Đang cài dở (dò lại do đổi cài đặt): không đè trạng thái,
                    // nếu không sẽ có hai đợt cài cùng ghi một file.
                    if matches!(t.ffmpeg_status, ToolStatus::Working(_, _)) {
                        return;
                    }
                    t.ffmpeg_status = if ffmpeg.is_some() {
                        match version_err {
                            Some(e) => ToolStatus::Failed(e),
                            None => ToolStatus::Ready,
                        }
                    } else {
                        ToolStatus::Missing
                    };
                    t.ffmpeg_path = ffmpeg;
                    t.ffmpeg_version = version;
                }
                sync_manager_tools(&tools, &manager);
                // Lần đầu mở app: tự cài như yt-dlp, người dùng không cần biết
                // ffmpeg là gì.
                if missing && auto_install && try_begin_install(&tools, Tool::Ffmpeg) {
                    run_ffmpeg_install(&tools, &manager).await;
                }
            });
        }

        // --- yt-dlp: đường dẫn trong cài đặt → bản app quản lý → PATH → tải mới ---
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        let custom_ytdlp = self.settings.ytdlp_path.clone();
        let channel = self.settings.update_channel;
        let gen = {
            let mut g = 0;
            if let Ok(mut t) = self.tools.lock() {
                t.ytdlp_gen += 1;
                g = t.ytdlp_gen;
            }
            g
        };
        self.rt.spawn(async move {
            match custom_ytdlp
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .or_else(ytdlp::find_existing)
                .or_else(|| paths::find_in_path(ytdlp::binary_name()))
            {
                Some(path) => {
                    let (version, version_err) = match ytdlp::version(&path).await {
                        Ok(v) => (Some(v), None),
                        Err(e) => (None, Some(e.to_string())),
                    };
                    let is_managed = path == ytdlp::managed_path();
                    // Probe cũ về trễ hơn lần dò mới: bỏ qua toàn bộ đợt này.
                    if tools.lock().map(|t| t.ytdlp_gen != gen).unwrap_or(false) {
                        return;
                    }
                    let version_err_saved = version_err.clone();
                    if let Ok(mut t) = tools.lock() {
                        t.ytdlp_path = Some(path);
                        t.ytdlp_version = version.clone();
                        t.ytdlp_status = match version_err {
                            Some(e) => ToolStatus::Failed(e),
                            None => ToolStatus::Ready,
                        };
                    }
                    sync_manager_tools(&tools, &manager);
                    // Tự kiểm tra và cài bản mới mỗi lần mở app — chỉ cho bản app quản lý,
                    // không ghi đè đường dẫn tuỳ chỉnh hay bản trên PATH của người dùng.
                    if is_managed && check_due {
                      if let Ok(latest) = ytdlp::latest_version(channel).await {
                        if is_newer_version(&latest, version.as_deref().unwrap_or("")) {
                          if try_begin_install(&tools, Tool::Ytdlp) {
                            match install_with_progress(&tools, Tool::Ytdlp, channel).await {
                                Ok(version) => finish_ytdlp_install(&tools, Ok(version)),
                                // Giữ bản cũ (vẫn chạy được), chỉ báo lỗi cập nhật.
                                Err(e) => {
                                    if let Ok(mut t) = tools.lock() {
                                        // Bản cũ chạy được thì giữ Ready; lỗi từ đầu thì giữ Failed.
                                        t.ytdlp_status = match &version_err_saved {
                                            Some(msg) => ToolStatus::Failed(msg.clone()),
                                            None => ToolStatus::Ready,
                                        };
                                        t.ytdlp_update = UpdateCheck::Failed(e.to_string());
                                    }
                                }
                            }
                          }
                        } else if let Ok(mut t) = tools.lock() {
                            t.ytdlp_update = UpdateCheck::UpToDate;
                        }
                      }
                    }
                    // Mất mạng: bỏ qua, không báo lỗi khi vừa mở app.
                }
                None => {
                    if try_begin_install(&tools, Tool::Ytdlp) {
                        let result = install_with_progress(&tools, Tool::Ytdlp, channel).await;
                        finish_ytdlp_install(&tools, result);
                    }
                }
            }
            sync_manager_tools(&tools, &manager);
        });

        // --- JavaScript runtime (Deno/Node) cho yt-dlp ---
        self.refresh_js_runtime();
    }

    /// Dò JavaScript runtime theo cấu hình và cập nhật trạng thái.
    ///
    /// yt-dlp từ 2025.11.12 cần runtime này để giải mã chữ ký YouTube.
    fn refresh_js_runtime(&self) {
        let choice = self.settings.js_runtime;
        let found = jsruntime::resolve(choice);
        if let Ok(mut t) = self.tools.lock() {
            t.js_path = found.as_ref().map(|r| r.path.clone());
            t.js_kind = found.as_ref().map(|r| r.kind);
            t.js_status = match choice {
                // Người dùng chủ động tắt → không coi là lỗi.
                JsRuntimeChoice::None => ToolStatus::Ready,
                // Có file chưa đủ: chờ probe phiên bản ở nền xác nhận chạy được.
                _ if found.is_some() => ToolStatus::Unknown,
                _ => ToolStatus::Missing,
            };
        }
        // Đọc phiên bản ở nền để không làm chậm giao diện. Chỉ ghi khi đường
        // dẫn vẫn là runtime vừa dò (tránh probe cũ đè lựa chọn mới hơn).
        let tools = Arc::clone(&self.tools);
        if let Some(runtime) = found {
            self.rt.spawn(async move {
                let path = runtime.path.clone();
                match jsruntime::version(&path).await {
                    Ok(version) => {
                        if let Ok(mut t) = tools.lock() {
                            if t.js_path.as_deref() == Some(path.as_path()) {
                                t.js_version = Some(version);
                                t.js_status = ToolStatus::Ready;
                            }
                        }
                    }
                    Err(e) => {
                        if let Ok(mut t) = tools.lock() {
                            if t.js_path.as_deref() == Some(path.as_path()) {
                                t.js_status = ToolStatus::Failed(e.to_string());
                            }
                        }
                    }
                }
            });
        }
    }

    fn update_ytdlp(&mut self) {
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        let channel = self.settings.update_channel;
        if !try_begin_install(&tools, Tool::Ytdlp) {
            return;
        }
        self.rt.spawn(async move {
            let result = install_with_progress(&tools, Tool::Ytdlp, channel).await;
            finish_ytdlp_install(&tools, result);
            sync_manager_tools(&tools, &manager);
        });
    }

    fn install_js_runtime(&mut self) {
        let tools = Arc::clone(&self.tools);
        if !try_begin_install(&tools, Tool::Js) {
            return;
        }
        self.rt.spawn(async move {
            let result = install_with_progress(&tools, Tool::Js, UpdateChannel::Stable).await;
            if let Ok(mut t) = tools.lock() {
                match result {
                    Ok(version) => {
                        t.js_path = Some(jsruntime::managed_deno_path());
                        t.js_kind = Some(jsruntime::JsRuntimeKind::Deno);
                        t.js_version = Some(version);
                        t.js_status = ToolStatus::Ready;
                        t.js_update = UpdateCheck::UpToDate;
                    }
                    Err(e) => t.js_status = ToolStatus::Failed(e.to_string()),
                }
            }
        });
    }

    fn install_ffmpeg(&mut self) {
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        // Đặt trạng thái ngay để nút đổi sang "Đang tải…" (trước đây phải chờ
        // gói dữ liệu đầu tiên mới đổi, người dùng dễ bấm nhiều lần).
        if !try_begin_install(&tools, Tool::Ffmpeg) {
            return;
        }
        self.rt.spawn(async move {
            run_ffmpeg_install(&tools, &manager).await;
        });
    }

    /// Hỏi phiên bản mới nhất rồi so với bản đang cài. Chỉ khi có bản mới thì
    /// panel Cài đặt mới hiện nút cập nhật.
    fn check_update(&self, tool: Tool) {
        let tools = Arc::clone(&self.tools);
        let channel = self.settings.update_channel;
        if let Ok(mut t) = tools.lock() {
            *tool_parts(&mut t, tool).update = UpdateCheck::Checking;
        }
        self.rt.spawn(async move {
            let latest = tool.latest_version(channel).await;
            if let Ok(mut t) = tools.lock() {
                let current = tool_parts(&mut t, tool).version.clone();
                let result = match latest {
                    Ok(latest) => {
                        if is_newer_version(&latest, current.as_deref().unwrap_or("")) {
                            UpdateCheck::Available(latest)
                        } else {
                            UpdateCheck::UpToDate
                        }
                    }
                    Err(e) => UpdateCheck::Failed(e.to_string()),
                };
                *tool_parts(&mut t, tool).update = result;
            }
        });
    }

    // ------------------------------------------------------------------
    // File đã tải
    // ------------------------------------------------------------------

    /// Ghi các thẻ đã tải xong vào danh sách "Đã tải".
    ///
    /// Thẻ không bị xoá: người dùng cần thời gian bấm "Mở thư mục" / "Lưu
    /// thành…". Thẻ chỉ được đánh dấu `saved` sau khi lưu lịch sử thành công;
    /// lưu lỗi thì thử lại sau tối đa mỗi giây.
    fn collect_finished(&mut self, force: bool) {
        if !force
            && self
                .last_finished_failure
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1))
        {
            return;
        }
        // Gộp các lượt hoàn tất gần nhau: chờ 300ms sau phát hiện đầu tiên rồi
        // ghi history một lần thay vì đọc/ghi toàn file cho từng file xong.
        // `force` (xoá thẻ/thoát app) bỏ qua chờ đợi để không mất bản ghi.
        if !force {
            if let Some(since) = self.finished_pending_since {
                if since.elapsed() < std::time::Duration::from_millis(300) {
                    return;
                }
            }
        }
        let finished = {
            // Thứ tự khoá cards → jobs, giống `clear_idle_cards`.
            let Ok(cards) = self.cards.lock() else {
                return;
            };
            let Ok(jobs) = self.manager.jobs.lock() else {
                return;
            };
            let index: HashMap<String, usize> = jobs
                .iter()
                .enumerate()
                .map(|(i, j)| (j.id.clone(), i))
                .collect();
            let outcome = |id: &str| {
                index
                    .get(id)
                    .map(|&i| (jobs[i].status, jobs[i].path.clone()))
            };
            peek_finished(&cards, outcome, history::now_secs())
        };
        if finished.is_empty() {
            self.finished_pending_since = None;
            return;
        }
        if !force && self.finished_pending_since.is_none() {
            self.finished_pending_since = Some(std::time::Instant::now());
            return;
        }

        let mut items = Vec::with_capacity(finished.len());
        let mut job_ids: Vec<String> = Vec::with_capacity(finished.len());
        for (job_id, mut item) in finished {
            item.size_bytes = std::fs::metadata(&item.path).map(|m| m.len()).unwrap_or(0);
            job_ids.push(job_id);
            items.push(item);
        }
        let message = match items.as_slice() {
            [item] => format!("Đã tải xong \"{}\". Đã thêm vào mục Đã tải", item.title),
            _ => format!("Đã tải xong {} file. Đã thêm vào mục Đã tải", items.len()),
        };
        let saved = self.history.update(&self.history_path, |history| {
            for item in items {
                history.add(item);
            }
        });
        match saved {
            Ok(()) => {
                self.last_finished_failure = None;
                self.finished_pending_since = None;
                self.history_generation = self.history_generation.wrapping_add(1);
                if let Ok(mut cards) = self.cards.lock() {
                    // Job có thể đã bị thay bằng lần tải lại trong lúc lưu:
                    // chỉ đánh dấu thẻ còn trỏ đúng job vừa lưu.
                    for card in cards.iter_mut() {
                        if card.job.as_ref().is_some_and(|id| job_ids.contains(id)) {
                            Arc::make_mut(card).saved = true;
                        }
                    }
                } else {
                    // Đã lưu lịch sử nhưng chưa đánh dấu được thẻ: thử lại sau
                    // (lưu lại vô hại vì `add` trùng đường dẫn thì thay cũ).
                    self.last_finished_failure = Some(std::time::Instant::now());
                }
                self.notice.set(message, false);
            }
            Err(e) => {
                self.last_finished_failure = Some(std::time::Instant::now());
                self.finished_pending_since = None;
                let text = format!("Không lưu được danh sách đã tải: {e}");
                // Khung sau thử lưu lại (thẻ Done vẫn còn): đừng nhấp nháy
                // thông báo lặp mỗi lần thử.
                let unchanged = self
                    .notice
                    .get()
                    .is_some_and(|(current, is_error, _)| current == text && is_error);
                if !unchanged {
                    self.notice.set(text, true);
                }
            }
        }
    }

    /// Bỏ ảnh khỏi cache khi xoá thẻ — trừ ảnh mà mục "Đã tải" còn dùng.
    fn drop_thumbnail(&self, url: &str) {
        if url.is_empty() || self.history.items.iter().any(|i| i.thumbnail == url) {
            return;
        }
        if let Ok(mut thumbs) = self.thumbs.lock() {
            thumbs.remove(url);
        }
        self.egui_ctx.forget_image(&thumb_uri(url));
    }

    /// Thumbnail của thẻ/row đang thấy bị thiếu (chưa tải hoặc đã bị evict) thì tải lại một lần.
    /// `thumb_inflight` chặn spawn trùng mỗi frame, `thumb_failed` chặn lặp lại URL hỏng.
    fn ensure_thumbnail(&self, url: &str) {
        if url.is_empty() {
            return;
        }
        if self.thumbs.lock().map(|t| t.contains_key(url)).unwrap_or(false) {
            return;
        }
        let retry = self
            .thumb_failed
            .lock()
            .map(|mut s| thumb_retry_due(&mut s, url, std::time::Instant::now()))
            .unwrap_or(false);
        if !retry {
            return;
        }
        {
            let Ok(mut inflight) = self.thumb_inflight.lock() else {
                return;
            };
            if !inflight.insert(url.to_string()) {
                return;
            }
        }
        let client = self.client.clone();
        let thumbs = Arc::clone(&self.thumbs);
        let ctx = self.egui_ctx.clone();
        let inflight = Arc::clone(&self.thumb_inflight);
        let failed = Arc::clone(&self.thumb_failed);
        let url = url.to_string();
        self.rt.spawn(async move {
            let ok = cache_thumbnail(&client, &thumbs, url.clone(), Some(ctx)).await;
            if let Ok(mut s) = failed.lock() {
                if ok {
                    s.remove(&url);
                } else {
                    s.insert(url.clone(), std::time::Instant::now());
                }
            }
            if let Ok(mut s) = inflight.lock() {
                s.remove(&url);
            }
        });
    }

    /// File lịch sử còn trên đĩa không — dùng cache TTL thay vì `is_file()`
    /// mỗi khung hình (ổ ngoài ngủ/ổ mạng sẽ làm khựng giao diện).
    fn history_file_exists(&self, path: &Path) -> bool {
        let Ok(mut cache) = self.history_exists.lock() else {
            return path.is_file();
        };
        cached_file_exists(&mut cache, path, std::time::Instant::now(), HISTORY_EXISTS_TTL)
    }

    /// Lưu cài đặt; lỗi phải báo cho người dùng thay vì nuốt im lặng
    /// (thay đổi vẫn áp dụng trong phiên này, nhưng sẽ mất khi mở lại app).
    fn save_settings(&self) {
        if self.settings_readonly {
            return;
        }
        if let Err(e) = self.settings.save() {
            self.notice.set(format!("Không lưu được cài đặt: {e}"), true);
        }
    }

    fn update_history(&mut self, change: impl FnOnce(&mut History)) {
        match self.history.update(&self.history_path, change) {
            Ok(()) => {
                self.history_generation = self.history_generation.wrapping_add(1);
            }
            Err(e) => {
                self.notice
                    .set(format!("Không lưu được danh sách đã tải: {e}"), true);
            }
        }
    }

    /// Panel "Đã tải" có đang hiện không. Cửa sổ hẹp thì nhường chỗ cho Cài đặt.
    fn history_visible(&self, ctx: &egui::Context) -> bool {
        !self.settings.hide_history
            && !(self.show_settings && ctx.content_rect().width() < TWO_PANELS_MIN_WINDOW)
    }

    fn set_history_hidden(&mut self, hidden: bool) {
        self.settings.hide_history = hidden;
        self.save_settings();
    }

    fn toggle_history(&mut self, ctx: &egui::Context) {
        if self.history_visible(ctx) {
            self.set_history_hidden(true);
        } else {
            self.set_history_hidden(false);
            if !self.history_visible(ctx) {
                self.show_settings = false;
            }
        }
    }

    /// Chọn nơi lưu bản sao của một file đã tải.
    fn save_copy(&self, src: PathBuf, name: &str) {
        let Some(dest) = rfd::FileDialog::new()
            .set_file_name(name)
            .set_directory(src.parent().unwrap_or(&self.output_dir))
            .save_file()
        else {
            return;
        };
        // Copy ở luồng nền: file vài GB không làm treo cửa sổ.
        let notice = self.notice.clone();
        self.rt.spawn(async move {
            let src2 = src.clone();
            let dest2 = dest.clone();
            let copied =
                tokio::task::spawn_blocking(move || crate::download::copy_to(&src2, &dest2)).await;
            match copied {
                Ok(Ok(())) => notice.set(format!("Đã lưu: {}", dest.display()), false),
                Ok(Err(e)) => notice.set(e.to_string(), true),
                Err(_) => notice.set("Không lưu được file", true),
            }
        });
    }

    // ------------------------------------------------------------------
    // Tải thông tin video
    // ------------------------------------------------------------------

    fn fetch_all(&mut self) {
        let urls = parse_urls(&self.url_input);
        self.fetch_urls(urls);
    }

    /// Nhập danh sách URL từ file `.txt` (mỗi dòng một URL).
    fn import_urls_from_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Danh sách URL", &["txt"])
            .pick_file()
        else {
            return;
        };
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_IMPORT_FILE_BYTES {
            self.notice.set("File danh sách quá lớn (tối đa 2 MB)", true);
            return;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            self.notice.set("Không đọc được file danh sách URL", true);
            return;
        };
        let incoming = parse_urls(&text);
        if incoming.is_empty() {
            self.notice.set("File không chứa URL nào hợp lệ", true);
            return;
        }

        let mut merged = parse_urls(&self.url_input);
        let mut seen: HashSet<String> = merged.iter().cloned().collect();
        let mut added = 0usize;
        for url in incoming {
            if seen.insert(url.clone()) {
                merged.push(url);
                added += 1;
            }
        }
        self.url_input = merged.join("\n");
        self.pending_fetch = true;
        self.notice.set(format!("Đã nhập {added} URL từ file"), false);
    }

    /// Xoá các thẻ không còn phiên tải đang chạy (giữ lại thẻ đang tải).
    fn clear_idle_cards(&mut self) {
        // Ghi lịch sử các job vừa xong trước khi quên job cùng thẻ bị xoá.
        self.collect_finished(true);
        self.fetch_cancel.store(true, Ordering::Relaxed);
        let (forget_ids, thumb_urls, removed_uids) = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let manager = &self.manager;
            let ids: Vec<String> = cards.iter().filter_map(|c| c.job.clone()).collect();
            let statuses = manager.statuses(&ids);
            let mut kept: Vec<Arc<Card>> = Vec::new();
            let mut forget_ids: Vec<String> = Vec::new();
            let mut thumb_urls: Vec<String> = Vec::new();
            let mut removed_uids: Vec<u64> = Vec::new();
            for card in cards.drain(..) {
                let active = match &card.job {
                    Some(id) => matches!(
                        statuses.get(id),
                        Some(JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging)
                    ),
                    None => false,
                };
                if active {
                    kept.push(card);
                } else {
                    if !card.thumbnail.is_empty() {
                        thumb_urls.push(card.thumbnail.clone());
                    }
                    if let Some(id) = &card.job {
                        forget_ids.push(id.clone());
                    }
                    removed_uids.push(card.uid);
                }
            }
            *cards = kept;
            (forget_ids, thumb_urls, removed_uids)
        };
        for uid in &removed_uids {
            self.card_heights.remove(uid);
        }
        for url in &thumb_urls {
            self.drop_thumbnail(url);
        }
        for id in &forget_ids {
            self.manager.forget(id);
        }
        self.prune_waiting();
    }

    /// Bỏ các lượt chờ ffmpeg mà thẻ không còn nữa.
    fn prune_waiting(&mut self) {
        if let Ok(cards) = self.cards.lock() {
            self.waiting_ffmpeg
                .retain(|(url, _)| cards.iter().any(|c| &c.url == url));
        }
    }

    /// Dọn các thẻ đã tải xong (file và mục "Đã tải" vẫn giữ nguyên).
    /// `url = None` dọn tất cả.
    fn remove_saved_cards(&mut self, url: Option<&str>) {
        let removed: Vec<Arc<Card>> = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let (removed, kept) = cards
                .drain(..)
                .partition(|c| c.saved && url.is_none_or(|u| c.url == u));
            *cards = kept;
            removed
        };
        for card in removed {
            self.card_heights.remove(&card.uid);
            self.drop_thumbnail(&card.thumbnail);
            if let Some(id) = &card.job {
                self.manager.forget(id);
            }
        }
    }

    /// Xoá một thẻ theo `uid`; nếu đang tải thì huỷ phiên tải trước.
    /// Ghi lịch sử job vừa xong trước: quên job là mất cơ hội ghi bản ghi.
    fn remove_card(&mut self, uid: u64) {
        self.collect_finished(true);
        let removed = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let Some(pos) = cards.iter().position(|c| c.uid == uid) else {
                return;
            };
            cards.remove(pos)
        };
        self.card_heights.remove(&removed.uid);
        self.drop_thumbnail(&removed.thumbnail);
        if let Some(id) = removed.job.clone() {
            match self.manager.find(&id).map(|j| j.status) {
                Some(JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging) => {
                    self.manager.cancel(&id);
                }
                Some(_) => self.manager.forget(&id),
                None => {}
            }
        }
        self.prune_waiting();
    }

    fn fetch_urls(&mut self, urls: Vec<String>) {
        if urls.is_empty() {
            self.notice.set("Chưa nhập URL nào hợp lệ", true);
            return;
        }
        if self.fetching.load(Ordering::Relaxed) {
            self.notice.set("Đang lấy thông tin. Đợi đợt này xong rồi lấy tiếp", false);
            return;
        }

        let ytdlp = self.tools.lock().ok().and_then(|t| t.ytdlp_path.clone());
        let Some(ytdlp) = ytdlp else {
            let downloading = self
                .tools
                .lock()
                .map(|t| matches!(t.ytdlp_status, ToolStatus::Working(_, _) | ToolStatus::Unknown))
                .unwrap_or(false);
            self.notice.set(
                if downloading {
                    "Đang chuẩn bị yt-dlp. Vui lòng đợi vài giây rồi thử lại"
                } else {
                    "yt-dlp chưa sẵn sàng. Mở Cài đặt và bấm \"Tải yt-dlp\""
                },
                true,
            );
            return;
        };

        // Xoá thông báo cũ (trước đây lỗi cũ đọng lại mãi sau khi lấy thành công).
        self.notice.clear();

        // Giữ lại toàn bộ thẻ đang có (kể cả thẻ đang tải) và bỏ qua URL đã có thẻ.
        let mut pending: Vec<String> = {
            let Ok(cards) = self.cards.lock() else {
                return;
            };
            let existing: HashSet<&str> = cards.iter().map(|c| c.url.as_str()).collect();
            urls.iter()
                .filter(|u| !existing.contains(u.as_str()))
                .cloned()
                .collect()
        };
        if pending.is_empty() {
            self.notice.set("Những URL này đã có trong danh sách", false);
            return;
        }
        let skipped_urls = pending.len().saturating_sub(MAX_PENDING_URLS);
        pending.truncate(MAX_PENDING_URLS);

        // Tạo thẻ ngay để người dùng thấy trạng thái "Đang lấy thông tin…".
        let playlist_mode = self.settings.playlist_mode;
        let mut dropped_saved: Vec<Arc<Card>> = Vec::new();
        {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            // Vượt trần tổng thẻ: dọn thẻ đã tải xong cũ nhất (lịch sử đã giữ
            // bản ghi) để danh sách không phình theo từng đợt lấy thông tin.
            while cards.len() + pending.len() > MAX_TOTAL_CARDS {
                let Some(pos) = cards.iter().position(|c| c.saved) else {
                    break;
                };
                dropped_saved.push(cards.remove(pos));
            }
            for url in &pending {
                let mut card = Card::new(url.clone());
                card.offer_playlist = should_offer_playlist(url, playlist_mode);
                cards.push(Arc::new(card));
            }
        }
        for card in &dropped_saved {
            self.card_heights.remove(&card.uid);
            self.drop_thumbnail(&card.thumbnail);
            if let Some(id) = &card.job {
                self.manager.forget(id);
            }
        }
        self.spawn_fetch(ytdlp, pending, playlist_mode, skipped_urls);
    }

    /// Người dùng đồng ý lấy cả playlist của một link đang chỉ lấy một video.
    fn expand_playlist(&mut self, url: &str) {
        if self.fetching.load(Ordering::Relaxed) {
            self.notice.set("Đang lấy thông tin. Đợi đợt này xong rồi lấy tiếp", false);
            return;
        }
        let Some(ytdlp) = self.tools.lock().ok().and_then(|t| t.ytdlp_path.clone()) else {
            self.notice.set("yt-dlp chưa sẵn sàng. Thử lại sau giây lát", true);
            return;
        };
        // Thay thẻ ngay tại chỗ để danh sách playlist hiện đúng vị trí cũ.
        let old = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let Some(slot) = cards.iter_mut().find(|c| c.url == url && c.job.is_none()) else {
                return;
            };
            std::mem::replace(slot, Arc::new(Card::new(url.to_string())))
        };
        self.card_heights.remove(&old.uid);
        self.waiting_ffmpeg.retain(|(u, _)| u != url);
        self.notice.clear();
        self.spawn_fetch(ytdlp, vec![url.to_string()], PlaylistMode::Full, 0);
    }

    /// Lấy thông tin ở nền cho các URL đã có thẻ chờ.
    fn spawn_fetch(
        &mut self,
        ytdlp: PathBuf,
        pending: Vec<String>,
        playlist_mode: PlaylistMode,
        skipped_urls: usize,
    ) {
        self.fetching.store(true, Ordering::Relaxed);
        self.fetch_cancel.store(false, Ordering::Relaxed);

        let rt = self.rt.clone();
        let cards = Arc::clone(&self.cards);
        let thumbs = Arc::clone(&self.thumbs);
        let client = self.client.clone();
        let fetching = Arc::clone(&self.fetching);
        let fetch_cancel = Arc::clone(&self.fetch_cancel);
        let notice = self.notice.clone();
        let egui_ctx = self.egui_ctx.clone();
        let fetch_opts = info::FetchOptions {
            cookie_source: self.settings.cookie_source,
            cookies_file: Settings::trimmed(&self.settings.cookies_file),
            vcodec_prefix: self.settings.video_codec.vcodec_prefix().map(str::to_string),
            single: false,
        };

        rt.spawn(async move {
            // 1. Dò từng URL: là video đơn hay playlist/kênh/album.
            //    Không đoán bằng "list=" nên kênh YouTube, album SoundCloud và
            //    trang cá nhân cũng được nhận diện đúng.
            let resolved = resolve_targets(&ytdlp, &pending, fetch_opts.clone(), playlist_mode, &fetch_cancel).await;
            if fetch_cancel.load(Ordering::Relaxed) {
                fetching.store(false, Ordering::Relaxed);
                return;
            }

            // 2. Thay thẻ placeholder của playlist bằng từng video trong đó.
            // Giới hạn tổng thẻ mới trong đợt: kênh chục nghìn video không được
            // tạo chừng đó thẻ (khoá bị giữ lâu, UI treo, RAM phình) — phần dư
            // không tạo thẻ và báo trong thông báo cuối đợt.
            let mut truncated_count = 0usize;
            {
                let Ok(mut cs) = cards.lock() else {
                    fetching.store(false, Ordering::Relaxed);
                    return;
                };
                let mut existing: HashSet<String> =
                    cs.iter().map(|c| c.url.clone()).collect();
                let mut budget = MAX_INFO_PROBES;
                for (url, result) in &resolved {
                    let Ok(info::Probe::Playlist(list)) = result else {
                        continue;
                    };
                    if list.entries.is_empty() {
                        continue;
                    }
                    if let Some(pos) = cs.iter().position(|c| c.url == *url) {
                        existing.remove(url);
                        let mut new_cards: Vec<Arc<Card>> = Vec::new();
                        for entry in &list.entries {
                            if !existing.insert(entry.url.clone()) {
                                continue;
                            }
                            if budget == 0 {
                                truncated_count += 1;
                                continue;
                            }
                            budget -= 1;
                            let mut card = Card::new(entry.url.clone());
                            card.title = entry.title.clone();
                            new_cards.push(Arc::new(card));
                        }
                        cs.splice(pos..pos + 1, new_cards);
                    }
                }
            }

            // 3. Tách ra phần đã có thông tin và phần cần lấy thêm.
            // Chỉ nhắm các entry đã có thẻ sau bước 2: phần vượt ngân sách thẻ
            // không có thẻ để áp kết quả, dò thêm chỉ tốn thời gian và đếm lỗi ảo.
            let card_urls: Option<HashSet<String>> = cards
                .lock()
                .ok()
                .map(|cs| cs.iter().map(|c| c.url.clone()).collect());
            let mut targets: Vec<String> = Vec::new();
            let mut seen_targets: HashSet<String> = HashSet::new();
            let mut thumb_urls: Vec<String> = Vec::new();
            let mut ok_count = 0usize;
            let mut failed = 0usize;
            for (url, result) in &resolved {
                match result {
                    Ok(info::Probe::Video(mi)) => {
                        apply_info(&cards, url, mi, false);
                        if !mi.thumbnail.is_empty() {
                            thumb_urls.push(mi.thumbnail.clone());
                        }
                        ok_count += 1;
                    }
                    Ok(info::Probe::Playlist(list)) => {
                        for entry in &list.entries {
                            let has_card = card_urls
                                .as_ref()
                                .is_none_or(|urls| urls.contains(&entry.url));
                            if has_card && seen_targets.insert(entry.url.clone()) {
                                targets.push(entry.url.clone());
                            }
                        }
                    }
                    Err(e) => {
                        set_card_error(&cards, url, e);
                        failed += 1;
                    }
                }
            }

            // 3b. Tải thumbnail của video đơn ở nền (song song với bước 4):
            // thumbnail chậm không được chặn việc dò playlist. `cache_thumbnail`
            // tự bỏ qua URL đã có, ở đây dedup thêm các URL trùng trong đợt.
            {
                let mut seen_thumbs: HashSet<String> = HashSet::new();
                thumb_urls.retain(|u| seen_thumbs.insert(u.clone()));
                let client = client.clone();
                let thumbs = thumbs.clone();
                let ctx = egui_ctx.clone();
                let cancel = fetch_cancel.clone();
                tokio::spawn(async move {
                    run_with_concurrency(thumb_urls, FETCH_CONCURRENCY, &cancel, |url| {
                        let client = client.clone();
                        let thumbs = thumbs.clone();
                        let ctx = ctx.clone();
                        async move {
                            cache_thumbnail(&client, &thumbs, url, Some(ctx)).await;
                        }
                    })
                    .await;
                });
            }
            if fetch_cancel.load(Ordering::Relaxed) {
                fetching.store(false, Ordering::Relaxed);
                return;
            }

            // 4. Lấy thông tin chi tiết cho các video trong playlist — 4 video
            //    cùng lúc, tối đa `MAX_INFO_PROBES` video mỗi đợt.
            let (targets, skipped) = split_probe_targets(targets, MAX_INFO_PROBES);
            let skipped_count = skipped.len();
            for url in &skipped {
                set_card_error(
                    &cards,
                    url,
                    &format!(
                        "Đợt này chỉ lấy thông tin {MAX_INFO_PROBES} video đầu. \
                         Hãy thu hẹp danh sách rồi lấy lại phần còn lại"
                    ),
                );
            }
            let expected: HashSet<String> =
                pending.iter().chain(targets.iter()).cloned().collect();
            // Closure trả URL thumbnail của video lấy thành công (rỗng nếu video
            // không có thumbnail) để tải ở nền với giới hạn song song bên dưới,
            // thay vì spawn không giới hạn một task cho mỗi video.
            let results = run_with_concurrency(targets, FETCH_CONCURRENCY, &fetch_cancel, |url| {
                let ytdlp = ytdlp.clone();
                let cards = cards.clone();
                let mut opts = fetch_opts.clone();
                opts.single = true;
                async move {
                    match info::fetch(&ytdlp, &url, &opts).await {
                        Ok(mi) => {
                            apply_info(&cards, &url, &mi, false);
                            Some(mi.thumbnail)
                        }
                        Err(e) => {
                            set_card_error(&cards, &url, &e.to_string());
                            None
                        }
                    }
                }
            })
            .await;
            if fetch_cancel.load(Ordering::Relaxed) {
                fetching.store(false, Ordering::Relaxed);
                return;
            }
            let mut playlist_thumb_urls: Vec<String> = Vec::new();
            for thumb in results {
                match thumb {
                    Some(url) => {
                        ok_count += 1;
                        if !url.is_empty() {
                            playlist_thumb_urls.push(url);
                        }
                    }
                    None => failed += 1,
                }
            }
            failed += skipped_count;

            // Thumbnail playlist: tối đa FETCH_CONCURRENCY tải cùng lúc như
            // video đơn (bước 3b), khử trùng lặp trong đợt.
            {
                let mut seen_thumbs: HashSet<String> = HashSet::new();
                playlist_thumb_urls.retain(|u| seen_thumbs.insert(u.clone()));
                let client = client.clone();
                let thumbs = thumbs.clone();
                let ctx = egui_ctx.clone();
                run_with_concurrency(
                    playlist_thumb_urls,
                    FETCH_CONCURRENCY,
                    &fetch_cancel,
                    |url| {
                        let client = client.clone();
                        let thumbs = thumbs.clone();
                        let ctx = ctx.clone();
                        async move {
                            cache_thumbnail(&client, &thumbs, url, Some(ctx)).await;
                        }
                    },
                )
                .await;
            }
            if fetch_cancel.load(Ordering::Relaxed) {
                fetching.store(false, Ordering::Relaxed);
                return;
            }

            // 4b. URL nào không có kết quả (lỗi bên trong, task chết) thì báo lỗi
            //     cho thẻ — không để thẻ kẹt ở "Đang lấy thông tin…".
            let stuck: Vec<String> = match cards.lock() {
                Ok(cs) => expected
                    .iter()
                    .filter(|url| {
                        cs.iter().any(|c| {
                            &c.url == *url && matches!(c.state, CardState::Loading)
                        })
                    })
                    .cloned()
                    .collect(),
                Err(_) => Vec::new(),
            };
            for url in stuck {
                set_card_error(&cards, &url, "Không lấy được thông tin video");
                failed += 1;
            }

            // 5. Xong: cho phép bấm "Lấy thông tin" lại.
            fetching.store(false, Ordering::Relaxed);
            let mut skipped_note = if skipped_urls > 0 {
                format!(", bỏ qua {skipped_urls} URL vượt giới hạn {MAX_PENDING_URLS}")
            } else {
                String::new()
            };
            if truncated_count > 0 {
                skipped_note.push_str(&format!(
                    ", bỏ qua {truncated_count} video vượt giới hạn {MAX_INFO_PROBES} thẻ mỗi đợt"
                ));
            }
            if failed == 0 {
                notice.set(
                    format!("Đã lấy thông tin {ok_count} video{skipped_note}"),
                    false,
                );
            } else {
                notice.set(
                    format!("Đã lấy thông tin {ok_count} video, {failed} video lỗi{skipped_note}"),
                    failed > 0 && ok_count == 0,
                );
            }
        });
    }

    // ------------------------------------------------------------------
    // Tải về
    // ------------------------------------------------------------------

    /// Việc tải này có chắc chắn cần ffmpeg không (theo chế độ và cài đặt).
    fn needs_ffmpeg(&self, mode: FormatMode) -> bool {
        let mode_needs = match mode {
            FormatMode::Video => true,
            FormatMode::Audio => self.settings.audio_format.needs_ffmpeg(),
        };
        mode_needs
            || self.settings.embed_subtitles
            || (self.settings.subtitle_separate
                && Settings::trimmed(&self.settings.convert_subs).is_some())
            || self.settings.embed_thumbnail
            || self.settings.embed_metadata
            || self.settings.embed_chapters
            || self.settings.sponsorblock != SponsorBlockMode::Off
            || self.settings.split_chapters
            || Settings::trimmed(&self.settings.download_sections).is_some()
    }

    /// Chưa dò xong (`Unknown`) thì coi như có, để không chặn nhầm.
    fn ffmpeg_available(&self) -> bool {
        self.tools
            .lock()
            .map(|t| t.ffmpeg_path.is_some() || matches!(t.ffmpeg_status, ToolStatus::Unknown))
            .unwrap_or(true)
    }

    fn start_download(&mut self, url: &str, title: &str, format_id: Option<String>) {
        self.start_download_as(url, title, format_id, self.mode);
    }

    /// Có ffmpeg rồi thì tải tiếp những gì đang chờ.
    fn resume_waiting_downloads(&mut self) {
        if self.waiting_ffmpeg.is_empty() || !self.ffmpeg_available() {
            return;
        }
        // Chắc chắn bộ quản lý tải đã nhận đường dẫn ffmpeg trước khi tải.
        sync_manager_tools(&self.tools, &self.manager);
        for (url, mode) in std::mem::take(&mut self.waiting_ffmpeg) {
            // Đọc lại từ thẻ: người dùng có thể đã đổi chất lượng trong lúc chờ.
            let card = self.cards.lock().ok().and_then(|cs| {
                cs.iter()
                    .find(|c| c.url == url && c.state == CardState::Ready)
                    .map(|c| (c.title.clone(), c.selected.clone()))
            });
            if let Some((title, format_id)) = card {
                self.start_download_as(&url, &title, format_id, mode);
            }
        }
    }

    fn start_download_as(
        &mut self,
        url: &str,
        title: &str,
        format_id: Option<String>,
        mode: FormatMode,
    ) {
        // Thiếu ffmpeg: để tải xong mới lỗi thì file tạm bị xoá, tốn băng
        // thông. Xếp hàng chờ, banner phía trên mời cài ngay.
        if self.needs_ffmpeg(mode) && !self.ffmpeg_available() {
            self.waiting_ffmpeg.retain(|(u, _)| u != url);
            self.waiting_ffmpeg.push((url.to_string(), mode));
            return;
        }
        self.waiting_ffmpeg.retain(|(u, _)| u != url);
        let job_id = self
            .manager
            .start(url.to_string(), title.to_string(), mode, format_id);
        let old_job = if let Ok(mut cards) = self.cards.lock() {
            cards
                .iter_mut()
                .find(|c| c.url == url)
                .map(|card| {
                    let card = Arc::make_mut(card);
                    let old = card.job.replace(job_id.clone());
                    card.job_mode = mode;
                    card.saved = false;
                    old
                })
                .unwrap_or(None)
        } else {
            None
        };
        // Job cũ đã terminal mà không ai giữ sẽ nằm mãi trong Vec của JobManager.
        if let Some(old) = old_job.filter(|o| o != &job_id) {
            if matches!(
                self.manager.status_of(&old),
                Some(JobStatus::Done | JobStatus::Error | JobStatus::Cancelled)
            ) {
                self.manager.forget(&old);
            }
        }
    }

    /// Tải tất cả các thẻ đã sẵn sàng và được tick.
    fn download_all(&mut self) {
        let ready: Vec<(String, String, Option<String>)> = {
            let Ok(cards) = self.cards.lock() else {
                return;
            };
            let ids: Vec<String> = cards.iter().filter_map(|c| c.job.clone()).collect();
            let statuses = self.manager.statuses(&ids);
            cards
                .iter()
                .filter(|c| {
                    c.state == CardState::Ready
                        && c.chosen
                        && status_needs_download(
                            c.job.as_ref().and_then(|id| statuses.get(id).copied()),
                        )
                })
                .map(|c| (c.url.clone(), c.title.clone(), c.selected.clone()))
                .collect()
        };
        for (url, title, format_id) in ready {
            self.start_download(&url, &title, format_id);
        }
    }

    /// Chỉ tick các thẻ trong một khoảng, ví dụ "2-5" (đánh số từ 1), và bỏ
    /// tick phần còn lại. Trả về `false` nếu khoảng không hợp lệ.
    fn select_range(&mut self) -> bool {
        let Ok(mut cards) = self.cards.lock() else {
            return false;
        };
        let Some((start, end)) = parse_range(&self.range_input, cards.len()) else {
            self.notice.set(
                "Phạm vi không hợp lệ. Ví dụ: 2-5 (đánh số từ 1)",
                true,
            );
            return false;
        };
        for (idx, card) in cards.iter_mut().enumerate() {
            Arc::make_mut(card).chosen = (start..end).contains(&idx);
        }
        true
    }

    /// Đổi codec sau khi đã lấy thông tin: chip cũ có thể là VP9/AV1 đã lưu
    /// format_id cụ thể, tải thẳng sẽ thắng setting mới. Lấy lại thông tin
    /// theo codec mới rồi ghi đè vào chính thẻ đó (giữ nguyên thẻ đang tải và
    /// lịch sử tải của thẻ).
    fn refresh_cards_for_new_codec(&mut self) {
        let Some(ytdlp) = self.tools.lock().ok().and_then(|t| t.ytdlp_path.clone()) else {
            return;
        };
        let opts = info::FetchOptions {
            cookie_source: self.settings.cookie_source,
            cookies_file: Settings::trimmed(&self.settings.cookies_file),
            vcodec_prefix: self.settings.video_codec.vcodec_prefix().map(str::to_string),
            single: true,
        };
        if self.fetching.load(Ordering::Relaxed) {
            // Đang có đợt lấy thông tin chạy với codec cũ: giữ yêu cầu mới
            // nhất, `logic` sẽ khởi chạy khi đợt đó xong. Đổi codec nhiều
            // lần trong lúc chờ chỉ ghi đè yêu cầu này, không sinh thêm đợt.
            self.pending_codec_refresh = Some((ytdlp, opts));
            return;
        }
        if !Self::spawn_codec_refresh(
            Arc::clone(&self.rt),
            Arc::clone(&self.cards),
            Arc::clone(&self.fetch_cancel),
            Arc::clone(&self.fetching),
            self.notice.clone(),
            ytdlp.clone(),
            opts.clone(),
        ) {
            self.pending_codec_refresh = Some((ytdlp, opts));
        }
    }

    /// Khởi chạy đợt làm mới định dạng. Trả về `false` nếu chưa chiếm được
    /// cờ `fetching` (đợt khác đang chạy) để người gọi giữ yêu cầu chờ lại.
    fn spawn_codec_refresh(
        rt: Arc<tokio::runtime::Runtime>,
        cards: Arc<Mutex<Vec<Arc<Card>>>>,
        fetch_cancel: Arc<AtomicBool>,
        fetching: Arc<AtomicBool>,
        notice: Notice,
        ytdlp: PathBuf,
        opts: info::FetchOptions,
    ) -> bool {
        // Lọc thẻ ngay lúc chạy: lúc chờ đợt cũ xong danh sách đã có thể
        // thay đổi (xoá thẻ, bắt đầu tải...) so với lúc bấm đổi codec.
        let urls: Vec<String> = {
            let Ok(cards) = cards.lock() else {
                // Khoá thẻ hỏng thì thử lại cũng không được: coi như hết
                // việc thay vì lặp vô hạn mỗi khung hình.
                return true;
            };
            cards
                .iter()
                .filter(|c| c.state == CardState::Ready && (c.job.is_none() || c.saved))
                .map(|c| c.url.clone())
                .collect()
        };
        if urls.is_empty() {
            return true;
        }
        // Cùng trần với đợt fetch thường: tránh refetch hàng nghìn thẻ khi đổi codec.
        let (urls, skipped) = split_probe_targets(urls, MAX_INFO_PROBES);
        if !skipped.is_empty() {
            notice.set(
                format!(
                    "Chỉ làm mới định dạng {MAX_INFO_PROBES} thẻ đầu, bỏ qua {} thẻ vượt giới hạn",
                    skipped.len()
                ),
                false,
            );
        }
        if fetching
            .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        // Cờ huỷ có thể còn bật từ lần "Xoá danh sách": không reset thì
        // refresh bị huỷ ngay lập tức mà không báo lỗi. Chỉ reset sau khi
        // đã chiếm được cờ `fetching` của đợt refresh này.
        fetch_cancel.store(false, Ordering::Relaxed);
        rt.spawn(async move {
            let results = run_with_concurrency(urls, FETCH_CONCURRENCY, &fetch_cancel, |url| {
                let ytdlp = ytdlp.clone();
                let cards = cards.clone();
                let opts = opts.clone();
                async move {
                    // Lỗi: giữ thẻ cũ nguyên trạng. Đánh dấu lỗi ở đây sẽ
                    // xoá thông tin tốt sẵn có chỉ vì refresh trượt.
                    match info::fetch(&ytdlp, &url, &opts).await {
                        Ok(mi) => {
                            apply_info(&cards, &url, &mi, true);
                            true
                        }
                        Err(_) => false,
                    }
                }
            })
            .await;
            fetching.store(false, Ordering::Relaxed);
            let failed = results.iter().filter(|ok| !**ok).count();
            if failed > 0 {
                notice.set(
                    format!("Không làm mới được định dạng cho {failed} thẻ theo codec mới"),
                    true,
                );
            }
        });
        true
    }

    fn set_all_chosen(&mut self, chosen: bool) {
        if let Ok(mut cards) = self.cards.lock() {
            for card in cards.iter_mut() {
                Arc::make_mut(card).chosen = chosen;
            }
        }
    }

    // ------------------------------------------------------------------
    // Vẽ giao diện
    // ------------------------------------------------------------------

    fn jobs_snapshot(
        &self,
        cards: &[Arc<Card>],
    ) -> HashMap<String, JobView> {
        let wanted: HashSet<&str> = cards
            .iter()
            .filter_map(|c| c.job.as_deref())
            .collect();
        let mut map = HashMap::new();
        if wanted.is_empty() {
            return map;
        }
        if let Ok(jobs) = self.manager.jobs.lock() {
            for job in jobs.iter().filter(|j| wanted.contains(j.id.as_str())) {
                map.insert(job.id.clone(), JobView::from(job));
            }
        }
        map
    }

    fn top_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        egui::Panel::top("top")
            // Đường kẻ dưới header dùng màu viền tường minh thay vì đen đậm.
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(8, 8))
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show(ui, |ui| {
                // Chiều cao hàng phải biết trước: `ui.horizontal` chỉ nới dần theo
                // từng mục, nên mục thêm trước bị lệch lên so với mục cao thêm sau.
                let row = Vec2::new(ui.available_width(), TOP_BAR_HEIGHT);
                let layout = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    // Nút "Đã tải" ở mép trái — ngay trên panel "Đã tải".
                    // `history_visible` tự ẩn panel khi cửa sổ hẹp, nên nút
                    // cũng tự đồng bộ theo.
                    let shown = self.history_visible(ui.ctx());
                    let count = self.history.items.len();
                    if history_toggle_button(ui, shown, count, &pal)
                        .on_hover_text("Hiện/ẩn các file đã tải")
                        .clicked()
                    {
                        self.toggle_history(ui.ctx());
                    }

                    let (sep, _) =
                        ui.allocate_exact_size(Vec2::new(1.0, 30.0), egui::Sense::hover());
                    ui.painter()
                        .vline(sep.center().x, sep.y_range(), Stroke::new(1.0, pal.border));

                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::hover());
                    ui.painter().rect_filled(logo_rect, 9.0, pal.accent);
                    ui.painter().text(
                        logo_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "↓",
                        egui::FontId::new(18.0, bold_family()),
                        Color32::WHITE,
                    );

                    // Khối hai dòng: đo trước kích thước để egui canh giữa được cả khối.
                    let title = RichText::new("Tải video")
                        .size(18.0)
                        .bold_font()
                        .color(pal.fg);
                    let subtitle = RichText::new("yt-dlp · hỗ trợ 1000+ nguồn")
                        .size(SIZE_SECONDARY)
                        .color(pal.muted);
                    let measure = |text: &RichText| {
                        egui::WidgetText::from(text.clone())
                            .into_galley(
                                ui,
                                Some(egui::TextWrapMode::Extend),
                                f32::INFINITY,
                                egui::TextStyle::Body,
                            )
                            .size()
                    };
                    let (a, b) = (measure(&title), measure(&subtitle));
                    let block = Vec2::new(a.x.max(b.x), a.y + b.y);
                    let top_down = egui::Layout::top_down(egui::Align::Min);
                    ui.allocate_ui_with_layout(block, top_down, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(title);
                        ui.label(subtitle);
                    });

                    // Nhóm bên phải: dùng bố cục căn phải của egui nên không cần
                    // tính khoảng trống bằng số cố định.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, color) = match self.tools.lock() {
                            Ok(tools) => match &tools.ytdlp_status {
                                ToolStatus::Ready => {
                                    let version = tools.ytdlp_version.clone().unwrap_or_default();
                                    let label = if version.is_empty() {
                                        "yt-dlp".to_string()
                                    } else {
                                        format!("yt-dlp {version}")
                                    };
                                    (label, pal.success)
                                }
                                ToolStatus::Working(done, total) => (
                                    format!(
                                        "yt-dlp: tải {}/{}",
                                        format_bytes(*done as f64),
                                        format_bytes(*total as f64)
                                    ),
                                    pal.accent,
                                ),
                                ToolStatus::Missing => {
                                    ("yt-dlp: chưa có".to_string(), pal.error)
                                }
                                ToolStatus::Failed(e) => (format!("yt-dlp: {e}"), pal.error),
                                ToolStatus::Unknown => ("yt-dlp: …".to_string(), pal.muted),
                            },
                            // Khoá bị đơ (panic lúc giữ khoá) — không được làm sập app.
                            Err(_) => ("yt-dlp: …".to_string(), pal.muted),
                        };

                        let open_t = ui.ctx().animate_bool_with_time(
                            egui::Id::unique("settings_gear_anim"),
                            self.show_settings,
                            motion_time(ui, MOTION_TIME),
                        );
                        // Nền không đổi khi mở panel; trạng thái mở chỉ thể
                        // hiện bằng viền cam, chữ giữ nguyên như nút "Đã tải".
                        let gear = egui::Button::new(RichText::new("⚙  Cài đặt").color(pal.fg))
                        .fill(pal.card_bg)
                        .stroke(Stroke::new(1.0, pal.border.lerp_to_gamma(pal.accent, open_t)));
                        if ui.add(gear).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        ui.label(RichText::new(label).size(SIZE_SECONDARY).color(color));
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                    });
                });
            });
    }

    /// Thanh trạng thái phía dưới: số phiên tải và thư mục lưu.
    fn bottom_panel(
        &mut self,
        ui: &mut egui::Ui,
        cards: &[Arc<Card>],
        jobs: &HashMap<String, JobView>,
    ) {
        let pal = self.palette();
        let (mut waiting, mut active, mut failed) = (0usize, 0usize, 0usize);
        let total = {
            for card in cards {
                if let Some(job) = card
                    .job
                    .as_ref()
                    .and_then(|id| jobs.get(id.as_str()))
                {
                    match job.status {
                        JobStatus::Queued => waiting += 1,
                        JobStatus::Downloading | JobStatus::Merging => active += 1,
                        JobStatus::Error => failed += 1,
                        JobStatus::Done | JobStatus::Cancelled => {}
                    }
                }
            }
            cards.len()
        };

        egui::Panel::bottom("status_bar")
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let summary = format!(
                        "{total} trong danh sách · {active} đang tải · {waiting} chờ{}",
                        if failed > 0 {
                            format!(" · {failed} lỗi")
                        } else {
                            String::new()
                        }
                    );
                    ui.label(
                        RichText::new(summary)
                            .size(SIZE_SECONDARY)
                            .color(if active > 0 { pal.accent } else { pal.muted }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Lưu tại: {}",
                                    paths::shorten_path(&self.output_dir)
                                ))
                                .size(SIZE_SECONDARY)
                                .color(pal.muted),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if resp
                            .on_hover_text(format!(
                                "{}\n(bấm để mở thư mục)",
                                self.output_dir.display()
                            ))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            paths::open_dir(&self.output_dir);
                        }
                    });
                });
            });
    }

    fn central_panel(
        &mut self,
        ui: &mut egui::Ui,
        cards: &[Arc<Card>],
        jobs: &HashMap<String, JobView>,
    ) {
        let pal = self.palette();
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).fill(pal.bg))
            .show(ui, |ui| {
                // Nhãn dài (ví dụ thông báo lỗi) phải xuống dòng, nếu không
                // nội dung sẽ tràn sang phải và khung panel tràn lên đè panel
                // Cài đặt bên cạnh.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                // Cột nội dung giới hạn 760px và được đặt vào giữa vùng khả dụng.
                //
                // Vị trí cột được tính tay (không dùng add_space trong hàng ngang)
                // vì add_space sẽ làm chiều cao khả dụng của hàng ngang bị co về 0.
                let full = ui.max_rect();
                let width = (full.width() - 2.0 * SCROLL_GUTTER).min(MAX_CONTENT_WIDTH);
                let left = full.left() + ((full.width() - width) / 2.0).max(0.0);
                let column_rect = egui::Rect::from_min_size(
                    egui::pos2(left, full.top()),
                    egui::vec2(width, full.height()),
                );

                let mut column = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("content_column")
                        .max_rect(column_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let has_ready = cards.iter().any(|c| c.state == CardState::Ready);
                self.input_area(&mut column, &pal, has_ready);
                column.add_space(8.0);
                self.card_list(&mut column, &pal, cards, jobs);
            });
    }

    fn input_area(&mut self, ui: &mut egui::Ui, pal: &Palette, has_ready: bool) {
        // Ctrl+Enter chạy lấy thông tin. Phải bắt trước khi vẽ ô nhập để
        // event không bị TextEdit nuốt (ô nhập nhiều dòng nên Enter chỉ xuống dòng).
        let ctrl_enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
        if ctrl_enter {
            self.pending_fetch = true;
        }

        let mut fetch_clicked = false;

        // Khung nhập liệu liền khối: ô gõ và dải nút đáy dính liền trong
        // một khung bo góc, viền ngoài sáng lên màu nhấn khi ô gõ có focus.
        //
        // egui-winit đổi Ctrl+C/X/V thành Event::Copy/Cut/Paste rồi bỏ
        // luôn Event::Key, nên ta để egui tự xử lý: copy/cắt/dán trong
        // ô nhập và copy phần text đã bôi đen ở các label khác của app.
        //
        // Id của TextEdit lấy thẳng từ response để chắc chắn trùng với
        // id mà egui dùng lưu TextEditState — dùng để biết vùng đang bôi
        // đen khi Dán/Chép/Cắt/Chọn tất cả.
        let CompositeInput {
            response: edit_resp,
            rect: edit_rect,
            action,
        } = composite_input_box(
            ui,
            &mut self.url_input,
            Some(
                RichText::new("Dán URL, từ khoá tìm kiếm (ytsearch5:…). Mỗi dòng một mục")
                    .color(pal.placeholder),
            ),
            pal,
        );
        let edit_state_id = edit_resp.id;

        match action {
            Some(CompositeAction::Paste) => {
                if let Some(text) = clipboard::get_text() {
                    clipboard::paste(&mut self.url_input, &edit_state_id, ui.ctx(), &text);
                    edit_resp.request_focus();
                    self.pending_fetch = true;
                }
            }
            Some(CompositeAction::Clear) => {
                self.url_input.clear();
                self.last_url_input.clear();
                edit_resp.request_focus();
            }
            Some(CompositeAction::ImportFile) => {
                self.import_urls_from_file();
            }
            None => {}
        }

        self.url_context_menu(ui, edit_state_id, edit_rect);

        // Tự lấy thông tin khi dán link: phát hiện phần vừa thêm vào có dạng URL.
        if self.url_input != self.last_url_input {
            let added = inserted_middle(&self.last_url_input, &self.url_input);
            self.last_url_input = self.url_input.clone();
            // Chỉ coi là "dán" khi phần thêm vào đủ dài và có dạng URL — tránh
            // bắt khi người dùng gõ tay từng ký tự.
            if added.len() >= 8 && added.contains("://") {
                self.pending_fetch = true;
            }
        }

        // Hàng nút: MP4 | MP3 (nút gạt liền khối) + Lấy thông tin (giãn hết chiều
        // ngang). Nút này màu cam khi chưa có gì để tải; có video sẵn sàng rồi thì
        // lùi xuống nút phụ, nhường màu cam cho nút Tải.
        ui.horizontal(|ui| {
            let row_h = 36.0;
            segmented_toggle(
                ui,
                &mut self.mode,
                self.settings.audio_format.short_label(),
                Vec2::new(124.0, row_h),
                pal,
            );

            let fetching = self.fetching.load(Ordering::Relaxed);
            let spinner_w = if fetching && motion_enabled(ui) {
                24.0 + ui.spacing().item_spacing.x
            } else {
                0.0
            };
            // Nhãn "Đang lấy…" để không nhầm với đang tải video.
            let button = if fetching {
                egui::Button::new(RichText::new("Đang lấy…").color(Color32::WHITE).bold_font())
                    .fill(pal.muted)
                    .stroke(Stroke::new(1.0, pal.muted))
            } else if has_ready {
                secondary_button("Lấy thông tin", pal)
            } else {
                primary_button("Lấy thông tin", pal)
            };
            let fetch_w = (ui.available_width() - spinner_w).max(140.0);
            let resp = ui
                .add_enabled_ui(!fetching, |ui| ui.add_sized([fetch_w, row_h], button))
                .inner;
            if resp.clicked() {
                fetch_clicked = true;
            }

            if fetching {
                spinner(ui);
            }
        });

        ui.label(
            RichText::new(
                "Hỗ trợ kênh, playlist, album và tìm kiếm (ytsearch5:…) · Ctrl+Enter để lấy thông tin",
            )
            .size(SIZE_SECONDARY)
            .color(pal.muted),
        );

        // Thông báo dạng "pill" có nền nhạt, dễ nhìn hơn dòng chữ trơn.
        if let Some((text, is_error, seq)) = self.notice.get() {
            let (fg, bg) = if is_error {
                (pal.error, pal.error_soft)
            } else {
                (pal.success, pal.success_soft)
            };
            let t = appear_progress(ui, egui::Id::unique(("notice_appear", seq)), 0.25);
            ui.scope(|ui| {
                ui.multiply_opacity(t);
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, fg.gamma_multiply(0.35)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if is_error { "!" } else { "✓" })
                                    .bold_font()
                                    .color(fg),
                            );
                            ui.label(RichText::new(text).color(fg).size(SIZE_SECONDARY));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if close_button(ui, 22.0, pal).on_hover_text("Ẩn thông báo").clicked() {
                                    self.notice.clear();
                                }
                            });
                        });
                    });
            });
        }

        self.ffmpeg_banner(ui, pal);

        if fetch_clicked || self.pending_fetch {
            self.pending_fetch = false;
            self.fetch_all();
        }
    }

    /// Banner cài ffmpeg: tiến trình khi đang cài lần đầu, hoặc nút cài ngay
    /// khi có lượt tải đang phải chờ.
    fn ffmpeg_banner(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let Some((installed, status)) = self
            .tools
            .lock()
            .ok()
            .map(|t| (t.ffmpeg_path.is_some(), t.ffmpeg_status.clone()))
        else {
            return;
        };
        let waiting = self.waiting_ffmpeg.len();
        let installing = matches!(status, ToolStatus::Working(_, _));
        if installed || (waiting == 0 && !installing) {
            return;
        }
        let can_install = can_install_ffmpeg(&self.settings.ffmpeg_path);
        let queued = if waiting > 0 {
            format!(" {waiting} mục sẽ tự tải khi cài xong.")
        } else {
            String::new()
        };
        let (title, detail) = match &status {
            ToolStatus::Working(done, total) => (
                "Đang cài ffmpeg (bộ ghép hình và tiếng)…".to_string(),
                if *total > 0 {
                    format!(
                        "{} / {}.{queued}",
                        format_bytes(*done as f64),
                        format_bytes(*total as f64)
                    )
                } else {
                    format!("Chỉ cần cài một lần.{queued}")
                },
            ),
            ToolStatus::Failed(e) => (
                "Chưa cài được ffmpeg".to_string(),
                format!("{e}.{queued}"),
            ),
            _ if can_install => (
                "Cần cài thêm ffmpeg để tải".to_string(),
                format!(
                    "Bộ ghép hình và tiếng, khoảng {} MB, chỉ cài một lần.{queued}",
                    ffmpeg::WINDOWS_BUILD_SIZE_MB
                ),
            ),
            _ => (
                "Cần ffmpeg để tải".to_string(),
                format!("Cài ffmpeg rồi trỏ đường dẫn trong Cài đặt.{queued}"),
            ),
        };

        let (mut install, mut cancel) = (false, false);
        egui::Frame::new()
            .fill(pal.accent_soft)
            .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.5)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).bold_font().color(pal.fg));
                ui.label(RichText::new(detail).size(SIZE_SECONDARY).color(pal.fg));
                if let ToolStatus::Working(done, total) = status {
                    let pct = if total > 0 {
                        (done as f32 / total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let mut bar = egui::ProgressBar::new(pct)
                        .fill(pal.accent)
                        .desired_height(8.0);
                    if total == 0 {
                        bar = bar.animate(motion_enabled(ui));
                    }
                    ui.add(bar);
                }
                ui.horizontal(|ui| {
                    if !installing {
                        if can_install {
                            let label = if matches!(status, ToolStatus::Failed(_)) {
                                "Thử cài lại"
                            } else {
                                "Cài ffmpeg ngay"
                            };
                            install = ui.add(primary_button(label, pal)).clicked();
                        } else if ui.add(secondary_button("Mở Cài đặt", pal)).clicked() {
                            self.show_settings = true;
                        }
                    }
                    if waiting > 0 {
                        cancel = ui.add(secondary_button("Thôi không tải", pal)).clicked();
                    }
                });
            });
        if install {
            self.install_ffmpeg();
        }
        if cancel {
            self.waiting_ffmpeg.clear();
        }
    }

    fn url_context_menu(&mut self, ui: &mut egui::Ui, edit_state_id: egui::Id, edit_rect: egui::Rect) {
        // Chuột phải: egui không báo sự kiện này cho TextEdit nên phải tự bắt.
        let pointer_pos = ui.ctx().pointer_hover_pos();
        let right_click =
            ui.input_mut(|i| i.pointer.button_clicked(egui::PointerButton::Secondary));
        if right_click {
            let over_edit = pointer_pos
                .map(|p| edit_rect.expand(2.0).contains(p))
                .unwrap_or(false);
            if over_edit {
                self.ctx_menu_open = true;
                self.ctx_menu_pos = pointer_pos.unwrap_or(egui::Pos2::ZERO);
            } else {
                self.ctx_menu_open = false;
            }
        }

        let mut menu_open = self.ctx_menu_open;
        egui::Popup::new(
            edit_state_id.with("ctx_menu"),
            ui.ctx().clone(),
            self.ctx_menu_pos,
            egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL),
        )
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .style(egui::containers::menu::menu_style)
        .gap(0.0)
        .open_bool(&mut menu_open)
        .show(|ui| {
            ui.set_min_width(170.0);
            if ui.button("Dán").clicked() {
                if let Some(text) = clipboard::get_text() {
                    clipboard::paste(&mut self.url_input, &edit_state_id, ui.ctx(), &text);
                    self.pending_fetch = true;
                }
                ui.close();
            }
            if ui.button("Chép").clicked() {
                let selected = clipboard::selected_text(&self.url_input, &edit_state_id, ui.ctx());
                let content = if selected.is_empty() {
                    self.url_input.clone()
                } else {
                    selected
                };
                clipboard::set_text(content);
                ui.close();
            }
            if ui.button("Cắt").clicked() {
                let selected = clipboard::selected_text(&self.url_input, &edit_state_id, ui.ctx());
                if !selected.is_empty() {
                    clipboard::set_text(selected);
                    clipboard::cut(&mut self.url_input, &edit_state_id, ui.ctx());
                }
                ui.close();
            }
            if ui.button("Chọn tất cả").clicked() {
                clipboard::select_all(&self.url_input, &edit_state_id, ui.ctx());
                ui.close();
            }
            if ui.button("Xoá hết").clicked() {
                self.url_input.clear();
                self.last_url_input.clear();
                ui.close();
            }
        });
        self.ctx_menu_open = menu_open;

        // Ctrl+A: bôi đen toàn bộ (egui không tự xử lý phím này). Chỉ khi
        // chính ô URL đang có focus — ngược lại sẽ cướp phím của ô khác.
        let url_focused = ui.memory(|m| m.focused() == Some(edit_state_id));
        if url_focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::A)) {
            clipboard::select_all(&self.url_input, &edit_state_id, ui.ctx());
        }
    }

    /// Danh sách thẻ video (nằm trong cột nội dung đã căn giữa).
    fn card_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &Palette,
        cards: &[Arc<Card>],
        jobs: &HashMap<String, JobView>,
    ) {
        // Đếm bằng bản chụp job sẵn có (không khoá mỗi thẻ mỗi khung hình).
        let ready_count = cards
            .iter()
            .filter(|c| {
                c.state == CardState::Ready
                    && c.chosen
                    && !self.waiting_ffmpeg.iter().any(|(url, _)| *url == c.url)
                    && status_needs_download(
                        c.job.as_ref().and_then(|id| jobs.get(id)).map(|j| j.status),
                    )
            })
            .count();
        // Nút tải ghim ở đáy cột để danh sách dài vẫn luôn thấy hành động chính.
        if cards.len() > 1 && ready_count > 0 {
            egui::Panel::bottom("download_chosen")
                .exact_size(46.0)
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 4)))
                .show(ui, |ui| {
                    let button = primary_button(
                        &batch_download_label(
                            self.mode,
                            self.settings.audio_format,
                            ready_count,
                        ),
                        pal,
                    );
                    // Độ rộng vô hạn trong min_size làm vỡ bố cục — dùng add_sized.
                    if ui.add_sized([ui.available_width(), 38.0], button).clicked() {
                        self.download_all();
                    }
                });
        }

        // Thanh công cụ ghim phía trên danh sách: playlist dài vẫn bấm được ngay.
        if cards.len() > 1 {
            self.list_toolbar(ui, pal, cards);
        }

        // Vùng cuộn lấn sang phải một rãnh cho thanh cuộn, thẻ giữ đúng bề
        // rộng cột nên không dính vào thanh cuộn.
        let column_width = ui.available_width();
        let mut area = ui.available_rect_before_wrap();
        area.max.x += SCROLL_GUTTER;
        let mut list_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("card_list_area")
                .max_rect(area)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        list_ui.spacing_mut().scroll.bar_inner_margin = SCROLL_GAP;
        list_ui.spacing_mut().scroll.bar_outer_margin = 0.0;

        // id_salt riêng: mặc định mọi ScrollArea dùng chung id, sibling
        // cùng cột (ô nhập link) sẽ cuộn theo nhau.
        egui::ScrollArea::vertical()
            .id_salt("card_list_scroll")
            .auto_shrink([false, false])
            .show(&mut list_ui, |ui| {
                ui.set_max_width(column_width);
                if cards.is_empty() {
                    self.empty_state(ui, pal);
                    return;
                }

                let show_checkbox = cards.len() > 1;
                let mut actions = CardActions::default();

                // Dọn chiều cao của thẻ đã biến mất qua đường khác (ví dụ
                // thẻ playlist bị thay bằng các thẻ con trong task nền).
                if self.card_heights.len() > cards.len() {
                    let alive: HashSet<u64> = cards.iter().map(|c| c.uid).collect();
                    self.card_heights.retain(|uid, _| alive.contains(uid));
                }

                for card in cards.iter() {
                    // Thẻ ngoài vùng nhìn (+mép đệm) chỉ giữ chỗ bằng chiều
                    // cao đã đo lần trước: danh sách 500 thẻ không tốn công
                    // dựng toàn bộ mỗi khung hình.
                    // `est` là tổng độ dời con trỏ của một thẻ đã vẽ (kể cả
                    // khoảng đệm giữa các widget), không phải chiều cao khung.
                    let est = self.card_heights.get(&card.uid).copied().unwrap_or(150.0);
                    let top = ui.cursor().min.y;
                    let block = Rect::from_min_size(
                        pos2(ui.cursor().min.x, top),
                        Vec2::new(ui.available_width(), est),
                    );
                    if !block.intersects(ui.clip_rect().expand(600.0)) {
                        // Trừ một khoảng đệm: allocate tự cộng thêm vào sau widget.
                        ui.allocate_exact_size(
                            Vec2::new(
                                ui.available_width(),
                                (est - ui.spacing().item_spacing.y).max(1.0),
                            ),
                            egui::Sense::hover(),
                        );
                        continue;
                    }
                    // Thẻ mới mờ dần hiện ra và trượt nhẹ lên vị trí. Khoảng trống
                    // phía trên + phía dưới luôn bằng nhau nên các thẻ khác đứng yên.
                    let t = appear_progress(ui, egui::Id::unique(("card_appear", card.uid)), 0.3);
                    let rise = ((1.0 - t) * CARD_RISE).round();
                    // Mỗi thẻ phải nằm trong một phạm vi id riêng. `ui.scope` không
                    // tự sinh id khác nhau cho mỗi lần gọi trong vòng lặp, nên nếu
                    // không đặt id riêng thì chip chất lượng, nút Tải, nút xoá của
                    // các thẻ sẽ trùng id — egui chỉ giữ vị trí của thẻ cuối cùng
                    // và bấm vào thẻ khác sẽ không ăn.
                    ui.push_id(("card", card.uid), |ui| {
                        ui.multiply_opacity(t);
                        ui.add_space(rise);
                        self.render_card(ui, card, show_checkbox, pal, jobs, &mut actions);
                    });
                    ui.add_space(CARD_RISE - rise);
                    // Phải dùng min.y: max.y của con trỏ TopDown là vô cực.
                    let measured = (ui.cursor().min.y - top).max(1.0);
                    debug_assert!(measured.is_finite());
                    self.card_heights.insert(card.uid, measured);
                }

                ui.add_space(8.0);

                // Áp dụng hành động sau khi vẽ xong (tránh khoá lồng nhau).
                if let Some((uid, format_id)) = actions.select {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.uid == uid) {
                            Arc::make_mut(card).selected = Some(format_id);
                        }
                    }
                }
                if let Some(uid) = actions.remove {
                    self.remove_card(uid);
                }
                if let Some(url) = actions.retry_fetch {
                    // Bỏ thẻ lỗi rồi lấy thông tin lại từ đầu (kèm ảnh thu nhỏ
                    // cũ, không giữ lại ảnh của thẻ đã xoá).
                    let thumb = self.cards.lock().ok().and_then(|mut cs| {
                        let thumb = cs
                            .iter()
                            .find(|c| c.url == url)
                            .map(|c| c.thumbnail.clone());
                        let removed_uids: Vec<u64> = cs
                            .iter()
                            .filter(|c| c.url == url)
                            .map(|c| c.uid)
                            .collect();
                        cs.retain(|c| c.url != url);
                        for uid in removed_uids {
                            self.card_heights.remove(&uid);
                        }
                        thumb
                    });
                    if let Some(thumb) = thumb {
                        self.drop_thumbnail(&thumb);
                    }
                    self.fetch_urls(vec![url]);
                }
                if let Some(uid) = actions.toggle_chosen {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.uid == uid) {
                            let card = Arc::make_mut(card);
                            card.chosen = !card.chosen;
                        }
                    }
                }
                if let Some((url, title, format_id)) = actions.start {
                    self.start_download(&url, &title, format_id);
                }
                if let Some(url) = actions.reset {
                    let old = self.cards.lock().ok().and_then(|mut cs| {
                        let card = cs.iter_mut().find(|c| c.url == url)?;
                        let card = Arc::make_mut(card);
                        card.saved = false;
                        card.job.take()
                    });
                    if let Some(id) = old {
                        self.manager.forget(&id);
                    }
                }
                if let Some(url) = actions.unqueue {
                    self.waiting_ffmpeg.retain(|(u, _)| *u != url);
                }
                if let Some(url) = actions.dismiss_playlist {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.url == url) {
                            Arc::make_mut(card).offer_playlist = false;
                        }
                    }
                }
                if let Some(url) = actions.expand_playlist {
                    self.expand_playlist(&url);
                }
                if let Some(job_id) = actions.cancel {
                    self.manager.cancel(&job_id);
                }
                if let Some(path) = actions.reveal {
                    paths::reveal_in_file_manager(&path);
                }
                if let Some((src, name)) = actions.save_as {
                    self.save_copy(src, &name);
                }
            });
    }

    /// Thanh công cụ danh sách — chỉ hiện khi có nhiều hơn một video.
    fn list_toolbar(&mut self, ui: &mut egui::Ui, pal: &Palette, cards: &[Arc<Card>]) {
        let chosen_count = cards.iter().filter(|c| c.chosen).count();
        egui::Frame::new()
            .fill(pal.card_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Thanh được ghim nên phải gọn: cột hẹp tối đa hai hàng.
                ui.spacing_mut().button_padding.x = 10.0;
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Đã chọn {chosen_count}/{}", cards.len()))
                            .bold_font()
                            .size(SIZE_SECONDARY)
                            .color(pal.fg),
                    );
                    if ui.add(pill_button("Chọn tất cả")).clicked() {
                        self.set_all_chosen(true);
                    }
                    if ui.add(pill_button("Bỏ chọn")).clicked() {
                        self.set_all_chosen(false);
                    }
                    self.advanced_select_menu(ui, pal);
                    if cards.iter().any(|c| c.saved)
                        && ui.add(pill_button("Dọn đã xong")).clicked()
                    {
                        self.remove_saved_cards(None);
                    }
                    if ui.add(pill_button("Xoá danh sách")).clicked() {
                        self.clear_confirm = true;
                    }
                });
            });
    }

    /// Menu "Chọn nâng cao…": các cách chọn ít dùng.
    fn advanced_select_menu(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        // Mặc định menu đóng khi bấm vào bên trong — sẽ không gõ được vào ô nhập.
        // Kiểu menu mặc định cũng bỏ viền; giữ kiểu chung để ô nhập và nút rõ ràng.
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .style(egui::style::StyleModifier::default());
        egui::containers::menu::MenuButton::from_button(pill_button("Chọn nâng cao…"))
            .config(config)
            .ui(ui, |ui| {
                ui.label(
                    RichText::new("Chỉ chọn video theo số thứ tự")
                        .size(SIZE_SECONDARY)
                        .color(pal.muted),
                );
                ui.horizontal(|ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.range_input)
                            .desired_width(96.0)
                            .hint_text(example_hint("2-5", pal)),
                    );
                    let entered =
                        field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let clicked = ui.add(secondary_button("Chọn", pal)).clicked();
                    if (clicked || entered) && self.select_range() {
                        ui.close();
                    }
                });
            });
    }

    /// Màn hình trống: hướng dẫn 3 bước + các trang hỗ trợ.
    fn empty_state(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let t = appear_progress(ui, egui::Id::unique("empty_state_appear"), 0.4);
        ui.multiply_opacity(t);
        ui.add_space(28.0 + (1.0 - t) * 10.0);
        ui.vertical_centered(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), egui::Sense::hover());
            ui.painter().circle_filled(icon_rect.center(), 32.0, pal.accent_soft);
            ui.painter().text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "↓",
                egui::FontId::new(30.0, bold_family()),
                pal.accent,
            );
            ui.add_space(8.0);
            let heading = if self.history.items.is_empty() {
                "Chưa có video nào"
            } else {
                "Không còn video nào chờ tải"
            };
            ui.label(RichText::new(heading).size(17.0).bold_font().color(pal.fg));
            ui.add_space(12.0);

            let steps = [
                ("1", "Dán link video hoặc playlist vào ô phía trên"),
                ("2", "Chọn MP4 (video) hoặc âm thanh, rồi bấm “Lấy thông tin”"),
                ("3", "Bấm “Tải”. File tải xong được lưu vào mục “Đã tải”"),
            ];
            for (num, text) in steps {
                egui::Frame::new()
                    .fill(pal.card_bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width().min(520.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(num).bold_font().color(pal.accent));
                            ui.label(RichText::new(text).size(SIZE_SECONDARY + 0.5).color(pal.fg));
                        });
                    });
            }

            ui.add_space(14.0);
            ui.label(
                RichText::new("Hỗ trợ: YouTube · TikTok · Instagram · Facebook · X · SoundCloud")
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );

            if self.fetching.load(Ordering::Relaxed) {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    spinner(ui);
                    ui.label(
                        RichText::new("Đang lấy thông tin…")
                            .size(SIZE_SECONDARY)
                            .color(pal.accent),
                    );
                });
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_card(
        &mut self,
        ui: &mut egui::Ui,
        card: &Card,
        show_checkbox: bool,
        pal: &Palette,
        jobs: &HashMap<String, JobView>,
        actions: &mut CardActions,
    ) {
        let error_card = matches!(card.state, CardState::InfoError(_));
        let border = if error_card {
            pal.error_border
        } else {
            pal.border
        };

        egui::Frame::group(ui.style())
            .fill(if error_card { pal.error_soft } else { pal.card_bg })
            .stroke(Stroke::new(1.0, border))
            .corner_radius(12.0)
            .inner_margin(12.0)
            .shadow(egui::Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: pal.shadow,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if show_checkbox {
                        let mut chosen = card.chosen;
                        if checkbox(ui, &mut chosen, "", pal).changed() {
                            actions.toggle_chosen = Some(card.uid);
                        }
                        ui.add_space(4.0);
                    }

                    let thumb_key = card.thumbnail.clone();
                    let bytes = self
                        .thumbs
                        .lock()
                        .ok()
                        .and_then(|mut t| t.get_touch(&thumb_key));
                    match bytes {
                        Some(bytes) => {
                            let uri = thumb_uri(&thumb_key);
                            let image = egui::Image::from_bytes(uri, bytes)
                                .fit_to_exact_size(THUMB_SIZE)
                                .corner_radius(6.0);
                            // Ảnh vừa tải về mờ dần hiện ra thay cho khung chờ.
                            let t = appear_progress(
                                ui,
                                egui::Id::unique(("thumb_appear", card.uid)),
                                0.3,
                            );
                            ui.scope(|ui| {
                                ui.multiply_opacity(t);
                                ui.add(image);
                            });
                        }
                        None => {
                            if card.state == CardState::Ready {
                                self.ensure_thumbnail(&thumb_key);
                            }
                            // Khung placeholder phải đúng kích thước thumbnail.
                            // Dùng `Frame` ở đây sẽ bị co giãn theo bề ngang còn
                            // trống của `ui.horizontal`, đẩy cột chữ bên phải về
                            // ~0 px và làm chữ vỡ từng ký tự.
                            let (rect, _) =
                                ui.allocate_exact_size(THUMB_SIZE, egui::Sense::hover());
                            // Khi đang lấy thông tin, khung chờ "thở" nhẹ (skeleton).
                            let fill = if card.state == CardState::Loading && motion_enabled(ui) {
                                let time = ui.input(|i| i.time);
                                let pulse = ((time * 2.5).sin() * 0.5 + 0.5) as f32;
                                // Cap nhịp pulse ở 10fps: repaint mỗi vsync suốt đợt fetch tốn CPU vô ích.
                                ui.ctx()
                                    .request_repaint_after(std::time::Duration::from_millis(100));
                                pal.bg.lerp_to_gamma(pal.border, pulse * 0.8)
                            } else {
                                pal.bg
                            };
                            ui.painter().rect_filled(rect, 6.0, fill);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                match (&card.state, self.mode) {
                                    (CardState::Loading, _) => "…",
                                    (CardState::InfoError(_), _) => "!",
                                    (_, FormatMode::Audio) => "♪",
                                    _ => "▶",
                                },
                                egui::FontId::proportional(22.0),
                                pal.muted,
                            );
                        }
                    }

                    ui.add_space(6.0);

                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        // Đổi trạng thái (đang lấy → sẵn sàng / lỗi) thì nội dung
                        // mờ dần hiện ra thay vì nhảy đột ngột.
                        let state_key = match card.state {
                            CardState::Loading => 0u8,
                            CardState::Ready => 1,
                            CardState::InfoError(_) => 2,
                        };
                        let t = appear_progress(
                            ui,
                            egui::Id::unique(("card_state", card.uid, state_key)),
                            0.25,
                        );
                        ui.multiply_opacity(t);

                        match &card.state {
                            CardState::Loading => {
                                let removed = card_header(ui, pal, |ui| {
                                    ui.label(
                                        RichText::new("Đang lấy thông tin…")
                                            .color(pal.muted)
                                            .size(SIZE_SECONDARY),
                                    );
                                });
                                if removed {
                                    actions.remove = Some(card.uid);
                                }
                            }
                            CardState::InfoError(err) => {
                                let removed = card_header(ui, pal, |ui| {
                                    ui.label(
                                        RichText::new("Không lấy được video")
                                            .color(pal.error)
                                            .bold_font(),
                                    );
                                });
                                if removed {
                                    actions.remove = Some(card.uid);
                                }
                                ui.label(RichText::new(err).color(pal.error).size(SIZE_SECONDARY));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&card.url)
                                            .color(pal.muted)
                                            .size(SIZE_SECONDARY),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(4.0);
                                if ui.add(pill_button("Thử lại")).clicked() {
                                    actions.retry_fetch = Some(card.url.clone());
                                }
                            }
                            CardState::Ready => {
                                let title = if card.title.is_empty() {
                                    "Không tên"
                                } else {
                                    card.title.as_str()
                                };
                                let removed = card_header(ui, pal, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(title)
                                                .color(pal.fg)
                                                .bold_font()
                                                .size(14.0),
                                        )
                                        .truncate(),
                                    );
                                });
                                if removed {
                                    actions.remove = Some(card.uid);
                                }
                                let dur = info::format_duration(card.duration);
                                let meta = if card.uploader.is_empty() && dur.is_empty() {
                                    card.url.clone()
                                } else {
                                    format!(
                                        "{}{}",
                                        card.uploader,
                                        if dur.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · {dur}")
                                        }
                                    )
                                };
                                ui.label(
                                    RichText::new(meta).color(pal.muted).size(SIZE_SECONDARY),
                                );

                                if card.offer_playlist && card.job.is_none() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(
                                                "Link này nằm trong một playlist, đang lấy 1 video.",
                                            )
                                            .color(pal.chip_selected_fg)
                                            .size(SIZE_SECONDARY),
                                        );
                                        let idle = !self.fetching.load(Ordering::Relaxed);
                                        if ui
                                            .add_enabled(idle, pill_button("Lấy cả playlist"))
                                            .clicked()
                                        {
                                            actions.expand_playlist = Some(card.url.clone());
                                        }
                                        if ui.add(pill_button("Chỉ video này")).clicked() {
                                            actions.dismiss_playlist = Some(card.url.clone());
                                        }
                                    });
                                }

                                // Chip chất lượng — ẩn khi job đã bắt đầu vì lúc
                                // đó đổi chất lượng không còn tác dụng.
                                if self.mode == FormatMode::Video
                                    && card.formats.len() > 1
                                    && card.job.is_none()
                                {
                                    ui.add_space(6.0);
                                    let items: Vec<(String, bool)> = card
                                        .formats
                                        .iter()
                                        .map(|f| {
                                            let active =
                                                card.selected.as_deref() == Some(f.id.as_str());
                                            (format_label(f), active)
                                        })
                                        .collect();
                                    if let Some(picked) = chip_flow(ui, &items, card.uid, pal) {
                                        actions.select =
                                            Some((card.uid, card.formats[picked].id.clone()));
                                    }
                                }

                                ui.add_space(6.0);
                                // Checkbox chỉ hiện khi danh sách có nhiều video.
                                self.render_job_area(ui, card, show_checkbox, pal, jobs, actions);
                            }
                        }
                    });
                });
            });
    }

    fn render_job_area(
        &mut self,
        ui: &mut egui::Ui,
        card: &Card,
        in_list: bool,
        pal: &Palette,
        jobs: &HashMap<String, JobView>,
        actions: &mut CardActions,
    ) {
        if self.waiting_ffmpeg.iter().any(|(url, _)| *url == card.url) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Chờ có ffmpeg rồi tự tải")
                        .color(pal.accent)
                        .size(SIZE_SECONDARY),
                );
                if ui.add(pill_button("Hủy")).clicked() {
                    actions.unqueue = Some(card.url.clone());
                }
            });
            return;
        }
        let Some(job_id) = card.job.clone() else {
            // Chưa tải: chỉ có một video thì nút này là hành động chính (cam);
            // trong danh sách thì màu cam dành cho nút tải các video đã chọn.
            let label = match self.mode {
                FormatMode::Video => "⬇  Tải video MP4".to_string(),
                FormatMode::Audio => {
                    format!("⬇  Tải âm thanh {}", self.settings.audio_format.short_label())
                }
            };
            let button = if in_list {
                secondary_button(&label, pal)
            } else {
                primary_button(&label, pal)
            }
            .min_size(Vec2::new(150.0, 32.0));
            if ui.add(button).clicked() {
                actions.start = Some((
                    card.url.clone(),
                    card.title.clone(),
                    card.selected.clone(),
                ));
            }
            return;
        };

        let Some(job) = jobs.get(&job_id) else {
            ui.label(
                RichText::new("Đang chuẩn bị…")
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
            );
            return;
        };

        // Mỗi khi chuyển giai đoạn (đang tải → xong / lỗi / huỷ) thì phần
        // trạng thái mới mờ dần hiện ra.
        let phase = match job.status {
            JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging => 0u8,
            JobStatus::Done => 1,
            JobStatus::Error => 2,
            JobStatus::Cancelled => 3,
        };
        let t = appear_progress(ui, egui::Id::unique(("job_phase", &job_id, phase)), 0.25);
        ui.scope(|ui| {
            ui.multiply_opacity(t);
            match job.status {
                JobStatus::Done => {
                    egui::Frame::new()
                        .fill(pal.success_soft)
                        .stroke(Stroke::new(1.0, pal.success.gamma_multiply(0.35)))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("✓").bold_font().color(pal.success));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(job.filename.clone().unwrap_or_default())
                                            .color(pal.success)
                                            .size(SIZE_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.horizontal(|ui| {
                                if ui.add(pill_button("Mở thư mục")).clicked() {
                                    if let Some(p) = &job.path {
                                        actions.reveal = Some(p.clone());
                                    }
                                }
                                if ui.add(pill_button("Lưu thành…")).clicked() {
                                    if let Some(p) = &job.path {
                                        actions.save_as = Some((
                                            p.clone(),
                                            job.filename.clone().unwrap_or_default(),
                                        ));
                                    }
                                }
                                // Chỉ cho tải bản khác khi đã ghi vào "Đã tải".
                                if card.saved
                                    && ui
                                        .add(pill_button("Tải bản khác"))
                                        .on_hover_text(
                                            "Chọn lại chất lượng hoặc đổi MP4/âm thanh rồi tải",
                                        )
                                        .clicked()
                                {
                                    actions.reset = Some(card.url.clone());
                                }
                            });
                        });
                }
                JobStatus::Error => {
                    ui.label(
                        RichText::new(job.error.clone().unwrap_or_default())
                            .color(pal.error)
                            .size(SIZE_SECONDARY),
                    );
                    if ui.add(pill_button("Thử lại")).clicked() {
                        actions.start = Some((
                            card.url.clone(),
                            card.title.clone(),
                            card.selected.clone(),
                        ));
                    }
                }
                JobStatus::Cancelled => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Đã hủy").color(pal.muted).size(SIZE_SECONDARY),
                        );
                        if ui.add(pill_button("Tải lại")).clicked() {
                            actions.start = Some((
                                card.url.clone(),
                                card.title.clone(),
                                card.selected.clone(),
                            ));
                        }
                    });
                }
                _ => {
                    // Thanh tiến trình nằm trên một dòng riêng, dòng trạng thái và
                    // nút Hủy nằm dưới — tránh thanh chen chung hàng với nút.
                    //
                    // yt-dlp báo tiến trình theo từng nấc; làm mượt để thanh chạy
                    // đều thay vì giật cục mỗi lần cập nhật.
                    let pct = (job.percent / 100.0).clamp(0.0, 1.0);
                    let shown = ui.ctx().animate_value_with_time(
                        egui::Id::unique(("job_pct", &job_id)),
                        pct,
                        motion_time(ui, 0.35),
                    );
                    let mut bar = egui::ProgressBar::new(shown)
                        .fill(pal.accent)
                        .desired_height(16.0)
                        .show_percentage();
                    if job.total == 0 {
                        bar = bar.animate(motion_enabled(ui));
                    }
                    ui.add(bar);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(status_line(job)).color(pal.muted).size(SIZE_SECONDARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(pill_button("Hủy")).clicked() {
                                actions.cancel = Some(job_id.clone());
                            }
                        });
                    });
                }
            }
        });
    }

    // ------------------------------------------------------------------
    // Panel "Đã tải"
    // ------------------------------------------------------------------

    fn history_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        panel_header(ui, |ui| {
            ui.label(RichText::new("Đã tải").size(16.0).bold_font().color(pal.fg));
            ui.label(
                RichText::new(format!("{} file", self.history.items.len()))
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui, 26.0, &pal)
                    .on_hover_text("Ẩn panel (bấm \"Đã tải\" để mở lại)")
                    .clicked()
                {
                    self.set_history_hidden(true);
                }
            });
        });

        if self.history.items.is_empty() {
            ui.separator();
            ui.add(
                egui::Label::new(
                    RichText::new("File tải xong sẽ nằm ở đây.")
                        .size(SIZE_SECONDARY)
                        .color(pal.muted),
                )
                .wrap(),
            );
            return;
        }

        ui.add(
            egui::TextEdit::singleline(&mut self.history_search)
                .desired_width(f32::INFINITY)
                .hint_text(RichText::new("Tìm theo tên…").color(pal.placeholder)),
        );
        ui.horizontal(|ui| {
            if ui.add(pill_button("Mở thư mục lưu")).clicked() {
                paths::open_dir(&self.output_dir);
            }
            if ui.add(pill_button("Xoá lịch sử…"))
                .on_hover_text("Làm trống danh sách này, file trên máy vẫn giữ nguyên")
                .clicked()
            {
                self.history_confirm = true;
            }
        });
        ui.separator();

        // Lọc lại chỉ khi ô tìm hoặc history thay đổi, không lowercase toàn bộ 2000 mục mỗi frame.
        let indices: Vec<usize> = match &self.history_filter_cache {
            Some((query, generation, indices))
                if *query == self.history_search && *generation == self.history_generation =>
            {
                indices.clone()
            }
            _ => {
                let indices: Vec<usize> = self
                    .history
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.matches(&self.history_search))
                    .map(|(idx, _)| idx)
                    .collect();
                self.history_filter_cache = Some((
                    self.history_search.clone(),
                    self.history_generation,
                    indices.clone(),
                ));
                indices
            }
        };
        if indices.is_empty() {
            ui.label(
                RichText::new("Không tìm thấy file nào")
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );
            return;
        }

        let now = history::now_secs();
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("history_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, HISTORY_ROW_HEIGHT, indices.len(), |ui, rows| {
                for &idx in &indices[rows] {
                    let item = &self.history.items[idx];
                    ui.push_id(("downloaded", &item.path), |ui| {
                        self.history_row(ui, item, now, &pal, &mut action);
                    });
                }
            });

        match action {
            Some(HistoryAction::Open(path)) => {
                if let Err(e) = history::open_file(&path) {
                    self.notice.set(format!("Không mở được file: {e}"), true);
                }
            }
            Some(HistoryAction::Reveal(path)) => paths::reveal_in_file_manager(&path),
            Some(HistoryAction::SaveAs(path, name)) => self.save_copy(path, &name),
            Some(HistoryAction::Redownload(url)) => {
                // Thẻ "đã xong" cũ của link này còn trong danh sách thì thay mới.
                self.remove_saved_cards(Some(&url));
                self.fetch_urls(vec![url]);
            }
            Some(HistoryAction::Remove(path)) => {
                let thumb = self
                    .history
                    .items
                    .iter()
                    .find(|i| i.path == path)
                    .map(|i| i.thumbnail.clone());
                self.update_history(|history| history.remove(&path));
                if let Some(thumb) = thumb {
                    self.drop_thumbnail(&thumb);
                }
            }
            None => {}
        }
    }

    /// Một mục trong panel "Đã tải", cao đúng `HISTORY_ROW_HEIGHT`.
    fn history_row(
        &self,
        ui: &mut egui::Ui,
        item: &DownloadedItem,
        now: u64,
        pal: &Palette,
        action: &mut Option<HistoryAction>,
    ) {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), HISTORY_ROW_HEIGHT),
            egui::Sense::hover(),
        );
        ui.painter().rect(
            rect,
            10.0,
            pal.bg,
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(10.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut row;
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        let exists = self.history_file_exists(&item.path);

        ui.horizontal(|ui| {
            let bytes = self
                .thumbs
                .lock()
                .ok()
                .and_then(|mut t| t.get_touch(&item.thumbnail));
            match bytes {
                Some(bytes) => {
                    let uri = thumb_uri(&item.thumbnail);
                    ui.add(
                        egui::Image::from_bytes(uri, bytes)
                            .fit_to_exact_size(HISTORY_THUMB_SIZE)
                            .corner_radius(6.0),
                    );
                }
                None => {
                    self.ensure_thumbnail(&item.thumbnail);
                    let (thumb, _) =
                        ui.allocate_exact_size(HISTORY_THUMB_SIZE, egui::Sense::hover());
                    ui.painter().rect_filled(thumb, 6.0, pal.accent_soft);
                    ui.painter().text(
                        thumb.center(),
                        egui::Align2::CENTER_CENTER,
                        if item.audio { "♪" } else { "▶" },
                        egui::FontId::proportional(18.0),
                        pal.accent,
                    );
                }
            }
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&item.title)
                            .size(13.0)
                            .bold_font()
                            .color(pal.fg),
                    )
                    .truncate(),
                )
                .on_hover_text(item.path.display().to_string());
                let (meta, color) = if exists {
                    let mut parts = vec![item.format_label()];
                    if item.size_bytes > 0 {
                        parts.push(format_bytes_short(item.size_bytes as f64));
                    }
                    parts.push(history::age_label(now, item.finished_at));
                    parts.retain(|p| !p.is_empty());
                    (parts.join(" · "), pal.muted)
                } else {
                    ("Không còn thấy file".to_string(), pal.error)
                };
                ui.add(
                    egui::Label::new(RichText::new(meta).size(12.0).color(color)).truncate(),
                );
            });
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if exists {
                if ui.add(pill_button("Mở")).clicked() {
                    *action = Some(HistoryAction::Open(item.path.clone()));
                }
                if ui.add(pill_button("Thư mục")).clicked() {
                    *action = Some(HistoryAction::Reveal(item.path.clone()));
                }
            } else if ui.add(pill_button("Tải lại")).clicked() {
                *action = Some(HistoryAction::Redownload(item.url.clone()));
            }
            let more = pill_button("Thêm…");
            egui::containers::menu::MenuButton::from_button(more).ui(ui, |ui| {
                if exists {
                    if ui.button("Lưu thành…").clicked() {
                        *action = Some(HistoryAction::SaveAs(item.path.clone(), item.file_name()));
                        ui.close();
                    }
                    if ui.button("Tải lại").clicked() {
                        *action = Some(HistoryAction::Redownload(item.url.clone()));
                        ui.close();
                    }
                }
                if ui.button("Chép link").clicked() {
                    ui.ctx().copy_text(item.url.clone());
                    ui.close();
                }
                if ui
                    .button("Bỏ khỏi danh sách")
                    .on_hover_text("File trên máy vẫn được giữ")
                    .clicked()
                {
                    *action = Some(HistoryAction::Remove(item.path.clone()));
                    ui.close();
                }
            });
        });
    }

    // ------------------------------------------------------------------
    // Panel Cài đặt
    // ------------------------------------------------------------------

    /// Một mục công cụ trong panel Cài đặt: trạng thái, đường dẫn và nút
    /// "Kiểm tra cập nhật" — nút cập nhật chỉ hiện khi thật sự có bản mới.
    fn tool_section(&mut self, ui: &mut egui::Ui, tool: Tool, pal: &Palette) {
        let (name, status, version, path, update) = {
            let Ok(mut t) = self.tools.lock() else {
                return;
            };
            let p = tool_parts(&mut t, tool);
            (
                tool.name(),
                p.status.clone(),
                p.version.clone(),
                p.path.clone(),
                p.update.clone(),
            )
        };

        ui.label(RichText::new(name).bold_font().color(pal.fg));

        // App chỉ cài/cập nhật được Deno, không cài được Node.js.
        let node_only = tool == Tool::Js && self.settings.js_runtime == JsRuntimeChoice::Node;
        // Đã đặt đường dẫn riêng thì nút cài bản quản lý là vô ích (xem
        // `has_custom_tool_path`) — hiện gợi ý thay cho nút.
        let custom_path =
            has_custom_tool_path(tool, &self.settings.ytdlp_path, &self.settings.ffmpeg_path);
        let other_runtime = tool == Tool::Js
            && !matches!(
                self.tools.lock().ok().and_then(|t| t.js_kind),
                Some(jsruntime::JsRuntimeKind::Deno)
            );

        let (text, color) = match &status {
            ToolStatus::Ready => (
                match &version {
                    Some(v) => format!("Đã cài, phiên bản {v}"),
                    None => "Đã cài".to_string(),
                },
                pal.success,
            ),
            ToolStatus::Working(done, total) => (
                if *total > 0 {
                    format!(
                        "Đang tải {name}… {} / {}",
                        format_bytes(*done as f64),
                        format_bytes(*total as f64)
                    )
                } else {
                    format!("Đang tải {name}…")
                },
                pal.accent,
            ),
            ToolStatus::Missing if node_only => (
                "Chưa tìm thấy Node.js. Cài từ nodejs.org hoặc chọn Tự động".to_string(),
                pal.error,
            ),
            ToolStatus::Missing => (tool.missing_hint().to_string(), pal.error),
            ToolStatus::Failed(e) => (format!("Lỗi: {e}"), pal.error),
            ToolStatus::Unknown => ("Đang kiểm tra…".to_string(), pal.muted),
        };
        ui.horizontal(|ui| {
            if matches!(status, ToolStatus::Unknown) {
                spinner(ui);
            }
            ui.label(RichText::new(text).color(color).size(SIZE_SECONDARY));
        });
        if let Some(p) = &path {
            path_line(ui, p, pal);
        }

        let mut install = false;
        let mut check = false;
        match &status {
            ToolStatus::Unknown => {}
            ToolStatus::Missing if node_only => {}
            ToolStatus::Ready if other_runtime => {}
            ToolStatus::Working(done, total) => {
                let pct = if *total > 0 {
                    (*done as f32 / *total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let shown = ui.ctx().animate_value_with_time(
                    egui::Id::unique(("tool_pct", name)),
                    pct,
                    motion_time(ui, 0.35),
                );
                let mut bar = egui::ProgressBar::new(shown)
                    .fill(pal.accent)
                    .desired_height(8.0);
                if *total == 0 {
                    bar = bar.animate(motion_enabled(ui));
                }
                ui.add(bar);
            }
            ToolStatus::Missing | ToolStatus::Failed(_) => {
                if custom_path {
                    ui.label(
                        RichText::new(
                            "Đang dùng đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để app tự tải",
                        )
                        .color(pal.muted)
                        .size(SIZE_SECONDARY),
                    );
                } else {
                    let label = if matches!(status, ToolStatus::Failed(_)) {
                        "Thử tải lại".to_string()
                    } else if tool == Tool::Js {
                        "Tải Deno".to_string()
                    } else {
                        format!("Tải {name}")
                    };
                    if ui.add(primary_button(&label, pal)).clicked() {
                        install = true;
                    }
                }
            }
            ToolStatus::Ready if custom_path => {
                ui.label(
                    RichText::new("Đang dùng đường dẫn riêng. Hãy tự cập nhật file đó")
                        .color(pal.muted)
                        .size(SIZE_SECONDARY),
                );
            }
            ToolStatus::Ready => {
                ui.horizontal(|ui| match &update {
                    UpdateCheck::Checking => {
                        ui.add_enabled(false, secondary_button("Đang kiểm tra…", pal));
                        spinner(ui);
                    }
                    UpdateCheck::Available(v) => {
                        if ui.add(primary_button(&format!("Cập nhật lên {v}"), pal)).clicked() {
                            install = true;
                        }
                    }
                    _ => {
                        if ui.add(secondary_button("Kiểm tra cập nhật", pal)).clicked() {
                            check = true;
                        }
                    }
                });
                match &update {
                    UpdateCheck::UpToDate => {
                        ui.label(
                            RichText::new("✓ Đang dùng bản mới nhất")
                                .color(pal.success)
                                .size(SIZE_SECONDARY),
                        );
                    }
                    UpdateCheck::Available(_) => {
                        ui.label(
                            RichText::new("Có bản mới. Bấm để cập nhật")
                                .color(pal.accent)
                                .size(SIZE_SECONDARY),
                        );
                    }
                    UpdateCheck::Failed(e) => {
                        ui.label(
                            RichText::new(format!("Không kiểm tra được: {e}"))
                                .color(pal.error)
                                .size(SIZE_SECONDARY),
                        );
                    }
                    UpdateCheck::Idle | UpdateCheck::Checking => {}
                }
            }
        }

        if install {
            match tool {
                Tool::Ytdlp => self.update_ytdlp(),
                Tool::Ffmpeg => self.install_ffmpeg(),
                Tool::Js => self.install_js_runtime(),
            }
        }
        if check {
            self.check_update(tool);
        }
    }

    /// Panel Cài đặt: tiêu đề cố định ở trên, các nhóm cuộn bên dưới.
    ///
    /// Thứ tự nhóm đi từ việc người dùng hay chỉnh nhất (nơi lưu, định dạng,
    /// playlist) tới việc ít khi đụng tới (mạng, công cụ, giao diện). Mỗi nhóm là
    /// một hàm riêng để dễ đổi chỗ hoặc thêm cài đặt mới.
    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        // Panel hẹp (SETTINGS_WIDTH) nên mọi nhãn phải xuống dòng.
        //
        // Nếu không, một nhãn dài (ví dụ "Bản tải cho Windows khoảng 114 MB…")
        // sẽ tràn ra ngoài mép phải của panel. egui cỡ khung theo vùng nội
        // dung thực sự dùng, nên khung panel bị kéo giãn sang phải, cửa sổ
        // hiển thị bị cắt và người dùng chỉ thấy phần đuôi của chữ.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

        // Tiêu đề nằm ngoài vùng cuộn: nút đóng luôn thấy được dù đang cuộn xuống cuối.
        panel_header(ui, |ui| {
            ui.label(RichText::new("Cài đặt").size(16.0).bold_font().color(pal.fg));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui, 26.0, &pal).on_hover_text("Đóng (Esc)").clicked() {
                    self.show_settings = false;
                }
            });
        });
        // Khoảng cách tới đường kẻ gần bằng lề trên, để tiêu đề nằm giữa.
        ui.add(egui::Separator::default().spacing(1.0));

        let js_before = self.settings.js_runtime;
        let mut delta = SettingsDelta::default();

        // Bọc trong vùng cuộn dọc để nội dung không bị cắt khi cửa sổ thấp.
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.settings_downloads(ui, &pal, &mut delta);
                self.settings_playlist(ui, &pal, &mut delta);
                self.settings_subtitles(ui, &pal, &mut delta);
                self.settings_cutting(ui, &pal, &mut delta);
                self.settings_network(ui, &pal, &mut delta);
                self.settings_tools(ui, &pal, &mut delta);
                self.settings_appearance(ui, &pal);

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);

                // --- Thông tin kỹ thuật ---
                ui.collapsing("Thông tin kỹ thuật", |ui| {
                    ui.label(
                        RichText::new(format!("Cài đặt: {}", paths::settings_file().display()))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("Công cụ: {}", paths::tools_dir().display()))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                    ui.label(
                        RichText::new(format!("Phiên bản: {}", env!("CARGO_PKG_VERSION")))
                            .color(pal.muted)
                            .size(SIZE_SECONDARY),
                    );
                });
            });

        if delta.changed {
            self.save_settings();
            self.apply_download_options();
            if self.settings.js_runtime != js_before {
                self.refresh_js_runtime();
            }
        }
        if delta.codec_changed {
            self.refresh_cards_for_new_codec();
        }
        if delta.tools_changed {
            // Đường dẫn công cụ hoặc kênh cập nhật đã đổi → dò lại.
            self.resolve_tools();
        }
    }

    /// Nhóm 1 — Nơi lưu & định dạng: thư mục, tên file, video, âm thanh.
    fn settings_downloads(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Nơi lưu & định dạng", pal.fg, true, None, |ui| {
            setting_label(ui, "Lưu file vào", pal);
            path_line(ui, &self.output_dir, pal);
            ui.horizontal(|ui| {
                if ui.button("Chọn thư mục…").clicked() {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_directory(&self.output_dir)
                        .pick_folder()
                    {
                        self.output_dir = dir;
                        self.settings.set_output_dir(self.output_dir.clone());
                        self.save_settings();
                        self.manager.set_output_dir(self.output_dir.clone());
                    }
                }
                if ui.button("Mở thư mục").clicked() {
                    paths::open_dir(&self.output_dir);
                }
            });

            setting_label(ui, "Mẫu đặt tên file", pal);
            // Để trống = dùng mẫu mặc định. Trước đây ô luôn điền sẵn mẫu mặc
            // định nên không phân biệt được với giá trị người dùng nhập.
            let mut template = self.settings.filename_template.clone().unwrap_or_default();
            if template.trim() == crate::download::DEFAULT_FILENAME_TEMPLATE {
                template.clear();
            }
            let resp = ui.add(
                egui::TextEdit::singleline(&mut template)
                    .desired_width(f32::INFINITY)
                    .hint_text(example_hint(crate::download::DEFAULT_FILENAME_TEMPLATE, pal)),
            );
            if resp.changed() {
                self.settings.filename_template = Some(template);
                // Chỉ ghi đĩa khi rời ô nhập, không ghi mỗi ký tự.
                d.changed |= resp.lost_focus();
            }
            setting_hint(
                ui,
                "Để trống dùng mẫu mặc định. Có thể dùng %(title)s, %(uploader)s, %(id)s; \
                 nên giữ .%(ext)s ở cuối.",
                pal,
            );

            setting_label(ui, "Ưu tiên khi tải video (MP4)", pal);
            let new_codec = enum_combo(
                ui,
                "video_codec",
                self.settings.video_codec,
                &VideoCodec::all(),
                |c| c.label(),
            );
            if let Some(c) = new_codec {
                self.settings.video_codec = c;
                d.changed = true;
                d.codec_changed = true;
            }
            setting_hint(
                ui,
                "Chọn \"Ưu tiên tương thích\" nếu video không mở được trên TV hoặc điện thoại cũ. \
                 Đổi lại, YouTube thường chỉ có H.264 tới 1080p.",
                pal,
            );

            setting_label(ui, "Định dạng âm thanh", pal);
            let new_audio = enum_combo(
                ui,
                "audio_format",
                self.settings.audio_format,
                &AudioFormat::all(),
                |f| f.label(),
            );
            if let Some(f) = new_audio {
                self.settings.audio_format = f;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Dùng khi chọn nút âm thanh (bên cạnh MP4) ở màn hình chính.",
                pal,
            );
            // Chất lượng chỉ có ý nghĩa với MP3.
            if self.settings.audio_format == AudioFormat::Mp3 {
                setting_label(ui, "Chất lượng MP3", pal);
                let new_quality = enum_combo(
                    ui,
                    "mp3_quality",
                    self.settings.mp3_quality,
                    &Mp3Quality::all(),
                    |q| q.label(),
                );
                if let Some(q) = new_quality {
                    self.settings.mp3_quality = q;
                    d.changed = true;
                }
            }
        });
    }

    /// Nhóm 2 — Playlist, kênh và livestream.
    fn settings_playlist(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Playlist & livestream", pal.fg, false, None, |ui| {
            setting_label(ui, "Khi link là playlist hoặc kênh", pal);
            let new_playlist = enum_combo(
                ui,
                "playlist_mode",
                self.settings.playlist_mode,
                &PlaylistMode::all(),
                |m| m.label(),
            );
            if let Some(m) = new_playlist {
                self.settings.playlist_mode = m;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Tự động: link video tải một video, link playlist/kênh tải cả danh sách.",
                pal,
            );

            ui.add_space(10.0);
            d.changed |= checkbox(
                ui,
                &mut self.settings.download_archive,
                "Bỏ qua video đã tải trước đây",
                pal,
            )
            .changed();
            setting_hint(
                ui,
                "Dùng để tải lại playlist/kênh mà chỉ lấy video mới. Bỏ mục khỏi danh sách \
                 \"Đã tải\" không xoá ghi nhớ này.",
                pal,
            );

            setting_label(ui, "Nghỉ giữa các video (giây)", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.sleep_interval, "5-10", pal).lost_focus();
            setting_hint(ui, "Để trống = không nghỉ.", pal);

            setting_label(ui, "Bộ lọc video", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.match_filters, "!is_live", pal).lost_focus();
            setting_hint(
                ui,
                "Cú pháp yt-dlp: !is_live = bỏ qua livestream đang phát; duration > 60 = \
                 chỉ video dài hơn 1 phút. Để trống nếu không rõ.",
                pal,
            );

            setting_label(ui, "Livestream", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.live_from_start,
                "Tải livestream từ đầu buổi phát",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.wait_for_video,
                "Chờ nếu livestream/premiere chưa bắt đầu",
                pal,
            )
            .changed();
            setting_hint(ui, "Tải từ đầu chỉ hỗ trợ một số trang như YouTube, Twitch.", pal);
        });
    }

    /// Nhóm 3 — Phụ đề và thông tin nhúng vào file. Tuỳ chọn phụ đề chi tiết
    /// chỉ hiện khi đã bật nhúng hoặc lưu phụ đề.
    fn settings_subtitles(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Phụ đề & thông tin file", pal.fg, false, None, |ui| {
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_subtitles,
                "Nhúng phụ đề vào video (cần ffmpeg)",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.subtitle_separate,
                "Lưu phụ đề thành file riêng",
                pal,
            )
            .changed();

            if self.settings.embed_subtitles || self.settings.subtitle_separate {
                d.changed |= checkbox(
                    ui,
                    &mut self.settings.subtitle_auto,
                    "Lấy cả phụ đề tự động của YouTube",
                    pal,
                )
                .changed();

                setting_label(ui, "Ngôn ngữ phụ đề", pal);
                d.changed |=
                    opt_text_field(ui, &mut self.settings.subtitle_langs, "vi,en.*", pal).lost_focus();
                setting_hint(ui, "Để trống sẽ lấy tiếng Việt và tiếng Anh.", pal);

                setting_label(ui, "Chuyển phụ đề sang định dạng", pal);
                d.changed |=
                    opt_text_field(ui, &mut self.settings.convert_subs, "srt", pal).lost_focus();
                setting_hint(ui, "Để trống = giữ định dạng gốc. Chuyển định dạng cần ffmpeg.", pal);
            }

            setting_label(ui, "Thông tin đi kèm", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_thumbnail,
                "Nhúng ảnh bìa vào file (cần ffmpeg)",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_metadata,
                "Nhúng thông tin (tên, tác giả, album…) vào file (cần ffmpeg)",
                pal,
            )
            .changed();
        });
    }

    /// Nhóm 4 — Cắt đoạn: quảng cáo SponsorBlock, một đoạn thời gian, chapter.
    fn settings_cutting(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Cắt đoạn & chapter", pal.fg, false, None, |ui| {
            setting_label(ui, "Đoạn quảng cáo (SponsorBlock)", pal);
            let new_sb = enum_combo(
                ui,
                "sponsorblock",
                self.settings.sponsorblock,
                &SponsorBlockMode::all(),
                |m| m.label(),
            );
            if let Some(m) = new_sb {
                self.settings.sponsorblock = m;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Chỉ áp dụng cho YouTube, theo dữ liệu do cộng đồng đóng góp. Cần ffmpeg.",
                pal,
            );

            if self.settings.sponsorblock != SponsorBlockMode::Off {
                setting_label(ui, "Loại đoạn cần xử lý", pal);
                d.changed |= opt_text_field(
                    ui,
                    &mut self.settings.sponsorblock_categories,
                    "sponsor,intro,outro",
                    pal,
                )
                .lost_focus();
                setting_hint(
                    ui,
                    "Cách nhau bằng dấu phẩy. Để trống = chỉ đoạn tài trợ (sponsor).",
                    pal,
                );
            }

            setting_label(ui, "Chỉ tải một đoạn", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.download_sections, "*01:20-03:45", pal)
                    .lost_focus();
            setting_hint(
                ui,
                "Dấu * ở đầu nghĩa là khoảng thời gian. Áp dụng cho mọi video tải sau đó \
                 nên nhớ xoá khi xong. Để trống = tải cả video. Cần ffmpeg.",
                pal,
            );

            setting_label(ui, "Chapter", pal);
            d.changed |= checkbox(
                ui,
                &mut self.settings.embed_chapters,
                "Giữ các mốc chapter trong file (cần ffmpeg)",
                pal,
            )
            .changed();
            d.changed |= checkbox(
                ui,
                &mut self.settings.split_chapters,
                "Tách thành nhiều file theo chapter (cần ffmpeg)",
                pal,
            )
            .changed();
        });
    }

    /// Nhóm 5 — Mạng và đăng nhập: cookie, proxy, tốc độ, số luồng.
    fn settings_network(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        settings_section(ui, "Mạng & đăng nhập", pal.fg, false, None, |ui| {
            setting_label(ui, "Cookie đăng nhập từ trình duyệt", pal);
            let new_cookie = enum_combo(
                ui,
                "cookie_source",
                self.settings.cookie_source,
                &CookieSource::all(),
                |c| c.label(),
            );
            if let Some(c) = new_cookie {
                self.settings.cookie_source = c;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Dùng cho video cần đăng nhập. Chọn trình duyệt bạn đang đăng nhập.",
                pal,
            );

            setting_label(ui, "Hoặc dùng file cookies.txt", pal);
            let edit = path_field(
                ui,
                &mut self.settings.cookies_file,
                r"C:\Users\ten\cookies.txt",
                "cookies.txt",
                &["txt"],
                pal,
            );
            d.changed |= edit.committed;
            setting_hint(
                ui,
                "Nếu Chrome/Edge báo khoá cookie, hãy dùng file này. Có file thì app dùng file, \
                 bỏ qua trình duyệt.",
                pal,
            );

            setting_label(ui, "Proxy", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.proxy, "socks5://127.0.0.1:1080", pal)
                    .lost_focus();
            setting_hint(
                ui,
                "Chỉ điền khi mạng cần proxy. Để trống nếu không rõ.",
                pal,
            );

            setting_label(ui, "Giới hạn tốc độ", pal);
            d.changed |=
                opt_text_field(ui, &mut self.settings.rate_limit, "2M", pal).lost_focus();
            setting_hint(
                ui,
                "Ví dụ 2M = 2 MB/giây, 500K = 500 KB/giây. Chỉ điền số thì hiểu là MB/giây. \
                 Để trống = không giới hạn.",
                pal,
            );

            setting_label(ui, "Số mảnh tải cùng lúc (mỗi video)", pal);
            // 0 (mặc định) đã là 1 mảnh nên không liệt kê thêm lựa chọn "1".
            const FRAGMENT_OPTIONS: [u32; 4] = [0, 2, 4, 8];
            let fragment_label = |n: u32| {
                if n == 0 {
                    "Mặc định (1 mảnh)".to_string()
                } else {
                    format!("{n} mảnh")
                }
            };
            let current_frag = self.settings.concurrent_fragments;
            let mut new_frag = None;
            egui::ComboBox::from_id_salt("concurrent_fragments")
                .width(ui.available_width())
                .selected_text(fragment_label(current_frag))
                .show_ui(ui, |ui| {
                    for n in FRAGMENT_OPTIONS {
                        if ui
                            .selectable_label(n == current_frag, fragment_label(n))
                            .clicked()
                        {
                            new_frag = Some(n);
                        }
                    }
                });
            if let Some(n) = new_frag {
                self.settings.concurrent_fragments = n;
                d.changed = true;
            }
            setting_hint(
                ui,
                "Tăng tốc video chia mảnh, không phải số video tải cùng lúc. \
                 Để Mặc định nếu mạng yếu.",
                pal,
            );
        });
    }

    /// Ghi nhận thao tác trên ô đường dẫn công cụ: chỉ dò lại công cụ khi giá
    /// trị thật sự đã đổi (rời ô nhập mà không sửa gì thì không làm gì cả).
    fn track_tool_path(&mut self, edit: PathEdit, d: &mut SettingsDelta) {
        if edit.changed {
            self.tool_path_dirty = true;
        }
        if edit.committed && self.tool_path_dirty {
            self.tool_path_dirty = false;
            d.changed = true;
            d.tools_changed = true;
        }
    }

    /// Nhóm 6 — Công cụ và cập nhật (yt-dlp, ffmpeg, JavaScript runtime).
    fn settings_tools(&mut self, ui: &mut egui::Ui, pal: &Palette, d: &mut SettingsDelta) {
        let (tools_missing, ffmpeg_missing) = self
            .tools
            .lock()
            .map(|t| {
                (
                    matches!(&t.ytdlp_status, ToolStatus::Missing | ToolStatus::Failed(_))
                        || matches!(&t.ffmpeg_status, ToolStatus::Missing | ToolStatus::Failed(_)),
                    t.ffmpeg_path.is_none(),
                )
            })
            .unwrap_or((false, false));
        // Thiếu công cụ thì tự mở nhóm này MỘT lần để người dùng thấy nút tải;
        // sau đó người dùng vẫn đóng lại được (trước đây bị ép mở mãi).
        let force_open = if tools_missing && !self.tools_auto_opened {
            self.tools_auto_opened = true;
            Some(true)
        } else {
            None
        };
        if !tools_missing {
            self.tools_auto_opened = false;
        }
        let title_color = if tools_missing { pal.error } else { pal.fg };

        settings_section(ui, "Công cụ & cập nhật", title_color, false, force_open, |ui| {
            ui.label(
                RichText::new(
                    "yt-dlp tải video, ffmpeg ghép hình và chuyển âm thanh, \
                     runtime giúp YouTube tải đủ định dạng.",
                )
                .color(pal.muted)
                .size(SIZE_SECONDARY),
            );

            ui.add_space(8.0);
            self.tool_section(ui, Tool::Ytdlp, pal);
            // Chỉ hiện nguồn khi đã có yt-dlp.
            if let Some(source) = self.tools.lock().ok().and_then(|t| t.ytdlp_path.clone()) {
                ui.label(
                    RichText::new(format!(
                        "Nguồn: {} · cập nhật từ {}",
                        ytdlp::source_label(&source),
                        ytdlp::repo_label(self.settings.update_channel)
                    ))
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
                );
            }

            setting_label(ui, "Kênh cập nhật yt-dlp", pal);
            let new_channel = enum_combo(
                ui,
                "update_channel",
                self.settings.update_channel,
                &UpdateChannel::all(),
                |c| c.label(),
            );
            if let Some(c) = new_channel {
                self.settings.update_channel = c;
                // Ép kiểm tra kênh mới ngay: nếu không, chặn 24 giờ trong
                // resolve_tools giữ nguyên trạng thái cập nhật của kênh cũ.
                self.settings.last_update_check_at = 0;
                d.changed = true;
                d.tools_changed = true;
            }
            setting_hint(
                ui,
                "Chỉ đổi khi tải YouTube bị lỗi. Bản Thử nghiệm cập nhật hằng ngày.",
                pal,
            );

            setting_label(ui, "Đường dẫn yt-dlp riêng", pal);
            let edit = path_field(
                ui,
                &mut self.settings.ytdlp_path,
                "yt-dlp.exe",
                "yt-dlp",
                EXE_EXT,
                pal,
            );
            self.track_tool_path(edit, d);
            setting_hint(ui, "Để trống = tự tìm.", pal);

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            self.tool_section(ui, Tool::Ffmpeg, pal);
            if ffmpeg_missing {
                setting_hint(
                    ui,
                    format!(
                        "Bản cho Windows khoảng {} MB. Cần để ghép video và chuyển âm thanh.",
                        ffmpeg::WINDOWS_BUILD_SIZE_MB
                    ),
                    pal,
                );
            }
            setting_label(ui, "Đường dẫn ffmpeg riêng", pal);
            let edit = path_field(
                ui,
                &mut self.settings.ffmpeg_path,
                "ffmpeg.exe",
                "ffmpeg",
                EXE_EXT,
                pal,
            );
            self.track_tool_path(edit, d);
            setting_hint(ui, "Để trống = tự tìm.", pal);

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            // `tool_section` đã có tiêu đề; khi tắt runtime thì tự vẽ tiêu đề.
            if self.settings.js_runtime == JsRuntimeChoice::None {
                ui.label(RichText::new(Tool::Js.name()).bold_font().color(pal.fg));
            } else {
                self.tool_section(ui, Tool::Js, pal);
            }
            setting_label(ui, "Runtime sử dụng", pal);
            let new_js = enum_combo(
                ui,
                "js_runtime",
                self.settings.js_runtime,
                &JsRuntimeChoice::all(),
                |c| c.label(),
            );
            if let Some(c) = new_js {
                self.settings.js_runtime = c;
                d.changed = true;
            }
            if self.settings.js_runtime == JsRuntimeChoice::None {
                setting_hint(
                    ui,
                    "Đã tắt. Video YouTube có thể thiếu định dạng chất lượng cao.",
                    pal,
                );
            } else {
                setting_hint(
                    ui,
                    "Giúp tải video YouTube chất lượng cao. Cứ để Tự động.",
                    pal,
                );
            }
        });
    }

    /// Nhóm 7 — Giao diện: chế độ sáng/tối, cỡ chữ, hiệu ứng.
    fn settings_appearance(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        settings_section(ui, "Giao diện", pal.fg, false, None, |ui| {
            setting_label(ui, "Chế độ sáng / tối", pal);
            let new_theme = enum_combo(ui, "theme", self.theme, &ThemeMode::all(), |t| t.label());
            if let Some(t) = new_theme {
                self.set_theme(t, ui.ctx().clone());
            }
            if self.theme == ThemeMode::System {
                setting_hint(ui, "Tự đổi sáng/tối theo cài đặt của Windows.", pal);
            }

            setting_label(ui, "Cỡ chữ và nút", pal);
            let new_scale = enum_combo(
                ui,
                "ui_scale",
                self.settings.ui_scale,
                &UiScale::all(),
                |s| s.label(),
            );
            if let Some(sc) = new_scale {
                self.set_ui_scale(sc, ui.ctx().clone());
            }

            ui.add_space(10.0);
            let mut reduce = self.settings.reduce_motion;
            if checkbox(ui, &mut reduce, "Giảm hiệu ứng chuyển động", pal).changed() {
                self.set_reduce_motion(reduce, ui.ctx().clone());
            }
            setting_hint(
                ui,
                "Tắt hiệu ứng trượt, mờ dần và vòng xoay chờ. Giao diện đổi ngay lập tức.",
                pal,
            );
        });
    }
}

impl eframe::App for App {
    /// Chạy trước `ui`, kể cả khi cửa sổ đang ẩn — file tải xong lúc thu nhỏ
    /// vẫn được ghi vào danh sách.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.collect_finished(false);
        self.resume_waiting_downloads();
        // Đang cài ffmpeg mà có lượt chờ: chạy tiếp để tự tải khi xong, kể cả
        // khi cửa sổ đang thu nhỏ.
        if !self.waiting_ffmpeg.is_empty()
            && self
                .tools
                .lock()
                .is_ok_and(|t| matches!(t.ffmpeg_status, ToolStatus::Working(_, _)))
        {
            ctx.request_repaint_after(REPAINT_INTERVAL);
        }
        // Yêu cầu refresh codec còn chờ từ lúc đang lấy thông tin: đợt cũ
        // xong mới khởi chạy, ngay trên luồng UI nên không đua với đợt mới.
        if !self.fetching.load(Ordering::Relaxed) {
            if let Some((ytdlp, opts)) = self.pending_codec_refresh.take() {
                if !Self::spawn_codec_refresh(
                    Arc::clone(&self.rt),
                    Arc::clone(&self.cards),
                    Arc::clone(&self.fetch_cancel),
                    Arc::clone(&self.fetching),
                    self.notice.clone(),
                    ytdlp.clone(),
                    opts.clone(),
                ) {
                    self.pending_codec_refresh = Some((ytdlp, opts));
                }
            }
        }
        // Còn phiên tải nào gắn với thẻ thì phải chạy tiếp để thu kết quả (kể
        // cả job vừa xong ngay sau lần thu ở trên).
        let pending = match (self.cards.lock(), self.manager.jobs.lock()) {
            (Ok(cards), Ok(jobs)) => {
                let active: HashSet<&str> = jobs
                    .iter()
                    .filter(|j| {
                        matches!(
                            j.status,
                            JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging
                        ) || (j.status == JobStatus::Done && j.path.is_some())
                    })
                    .map(|j| j.id.as_str())
                    .collect();
                cards
                    .iter()
                    .filter(|c| !c.saved)
                    .filter_map(|c| c.job.as_deref())
                    .any(|id| active.contains(id))
            }
            _ => false,
        };
        if pending {
            ctx.request_repaint_after(REPAINT_INTERVAL);
        }
        // Đợt cũ đã xong mà refresh chưa khởi chạy được (hiếm): hẹn khung
        // hình tiếp theo để thử lại, thay vì chờ người dùng động vào cửa sổ.
        if self.pending_codec_refresh.is_some() && !self.fetching.load(Ordering::Relaxed) {
            ctx.request_repaint_after(REPAINT_INTERVAL);
        }
    }

    /// Đóng app: lưu cài đặt còn treo trong ô nhập đang focus (chưa kịp
    /// `lost_focus`) và huỷ phiên tải đang chạy. `cancel` giết cả cây tiến
    /// trình nên `ffmpeg` con khi ghép file không thành mồ côi.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Ghi nốt lịch sử lượt vừa xong: thoát ngay sau khi tải xong không
        // được mất bản ghi vì cửa sổ chờ 300 ms chưa trôi qua.
        self.collect_finished(true);
        self.fetch_cancel.store(true, Ordering::Relaxed);
        let active_ids: Vec<String> = self
            .manager
            .jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .filter(|j| {
                        matches!(
                            j.status,
                            JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging
                        )
                    })
                    .map(|j| j.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for id in &active_ids {
            self.manager.cancel(id);
        }
        self.save_settings();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Ảnh chụp dùng chung cho cả khung hình: tránh clone + quét job lặp theo từng thẻ.
        let cards_snapshot: Vec<Arc<Card>> = self
            .cards
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        let jobs_snapshot = self.jobs_snapshot(&cards_snapshot);
        let needs_repaint = self.fetching.load(Ordering::Relaxed)
            || jobs_snapshot.values().any(|j| {
                matches!(
                    j.status,
                    JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging
                )
            })
            || self.tools.lock().map(|t| {
                matches!(t.ytdlp_status, ToolStatus::Working(_, _))
                    || matches!(t.ffmpeg_status, ToolStatus::Working(_, _) | ToolStatus::Unknown)
                    || matches!(t.js_status, ToolStatus::Working(_, _))
            }).unwrap_or(false);
        if needs_repaint {
            ui.ctx().request_repaint_after(REPAINT_INTERVAL);
        }
        // "Theo hệ thống": giao diện thực tế có thể đổi bất cứ lúc nào.
        self.effective_theme = ui.ctx().theme();
        self.sync_title_bar(ui.ctx());

        // Esc đóng panel Cài đặt.
        // Đang gõ trong một ô nhập thì Esc chỉ bỏ focus (egui tự xử lý), lần Esc sau mới đóng.
        if self.show_settings
            && ui.memory(|m| m.focused().is_none())
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.show_settings = false;
        }

        self.top_panel(ui);
        self.bottom_panel(ui, &cards_snapshot, &jobs_snapshot);

        // Panel Cài đặt trượt vào/ra từ mép phải (tức thì khi giảm hiệu ứng).
        // Panel "Đã tải" bên trái, tách hẳn khỏi danh sách chờ tải ở giữa.
        let show_history = self.history_visible(ui.ctx());
        let mut history_open = show_history;
        fixed_side_panel(
            ui,
            egui::Panel::left("downloaded").frame(side_frame(ui.style(), &self.palette())),
            HISTORY_WIDTH,
            true,
            &mut history_open,
            |ui| self.history_panel(ui),
        );
        // Người dùng kéo mép panel để thu lại.
        if show_history && !history_open {
            self.set_history_hidden(true);
        }

        let mut settings_open = self.show_settings;
        fixed_side_panel(
            ui,
            egui::Panel::right("settings").frame(side_frame(ui.style(), &self.palette())),
            SETTINGS_WIDTH,
            false,
            &mut settings_open,
            |ui| self.side_panel(ui),
        );
        // Người dùng kéo mép panel để thu lại. Chỉ ghi chiều đóng, vì nút ✕ trong
        // panel có thể đã đổi `show_settings` trong lúc vẽ.
        if !settings_open {
            self.show_settings = false;
        }

        self.central_panel(ui, &cards_snapshot, &jobs_snapshot);

        // Hộp xác nhận trước khi xoá lịch sử tải.
        if self.history_confirm {
            let mut window_open = true;
            let mut close = false;
            egui::Window::new("Xoá lịch sử tải")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .open(&mut window_open)
                .show(ui.ctx(), |ui| {
                    ui.label(format!(
                        "Xoá {} mục khỏi danh sách Đã tải? File trên máy vẫn được giữ.",
                        self.history.items.len()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Huỷ").clicked() {
                            close = true;
                        }
                        if ui.button("Xoá").clicked() {
                            let thumbs: Vec<String> = self
                                .history
                                .items
                                .iter()
                                .map(|i| i.thumbnail.clone())
                                .collect();
                            self.update_history(|history| history.items.clear());
                            for thumb in &thumbs {
                                self.drop_thumbnail(thumb);
                            }
                            close = true;
                        }
                    });
                });
            self.history_confirm = window_open && !close;
        }

        // Hộp xác nhận trước khi xoá danh sách.
        if self.clear_confirm {
            let remove_count = cards_snapshot
                .iter()
                .filter(|c| {
                    !matches!(
                        c.job
                            .as_ref()
                            .and_then(|id| jobs_snapshot.get(id))
                            .map(|j| j.status),
                        Some(JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging)
                    )
                })
                .count();
            let mut window_open = true;
            let mut close = false;
            egui::Window::new("Xoá danh sách")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .open(&mut window_open)
                .show(ui.ctx(), |ui| {
                    ui.label(format!(
                        "Xoá {remove_count} thẻ khỏi danh sách? Thẻ đang tải vẫn được giữ."
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Huỷ").clicked() {
                            close = true;
                        }
                        if ui.button("Xoá").clicked() {
                            self.clear_idle_cards();
                            close = true;
                        }
                    });
                });
            self.clear_confirm = window_open && !close;
        }
    }
}

// ----------------------------------------------------------------------
// Tiện ích vẽ
// ----------------------------------------------------------------------

fn apply_style(style: &mut egui::Style, pal: &Palette) {
    style.visuals.panel_fill = pal.bg;
    style.visuals.window_fill = pal.card_bg;
    // Ô nhập liệu và thanh trượt dùng nền riêng thay vì màu mặc định của egui.
    style.visuals.extreme_bg_color = pal.input_bg;
    style.visuals.faint_bg_color = pal.chip_bg;

    // Chữ mặc định + viền theo bảng màu (dải phân cách dùng bg_stroke của noninteractive).
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.fg);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.accent);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.fg);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.fg);
    let radius = egui::CornerRadius::same(8);
    style.visuals.widgets.noninteractive.corner_radius = radius;
    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.widgets.hovered.corner_radius = radius;
    style.visuals.widgets.active.corner_radius = radius;
    style.visuals.widgets.open.corner_radius = radius;

    use egui::{FontFamily, FontId, TextStyle};
    style.text_styles.insert(TextStyle::Heading, FontId::new(20.0, bold_family()));
    style.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));
    style.visuals.hyperlink_color = pal.accent;
    // Con trỏ bàn tay khi rê lên nút (egui mặc định không đổi).
    style.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    // Nền chọn nhạt + chữ chọn vẫn đọc được (trước đây nền và chữ cùng màu cam
    // nên khi bôi đen chữ sẽ bị che hoàn toàn).
    style.visuals.selection.bg_fill = pal.accent_soft;
    style.visuals.selection.stroke = Stroke::new(1.0, pal.fg);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.fg);
    style.visuals.widgets.inactive.weak_bg_fill = pal.chip_bg;
    style.visuals.widgets.hovered.weak_bg_fill = pal.border;
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    // Vùng bấm lớn hơn cho bàn phím và chạm.
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    // Thanh cuộn luôn hiện, rộng cố định, không phình ra khi rê chuột.
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 8.0;
    // Tay cầm thanh cuộn rõ hơn mặc định (egui lấy màu từ widgets.*.bg_fill).
    style.visuals.widgets.inactive.bg_fill = pal.placeholder;
    style.visuals.widgets.hovered.bg_fill = pal.placeholder.gamma_multiply(0.9);
    style.visuals.widgets.active.bg_fill = pal.placeholder.gamma_multiply(0.75);
    // Cho phép bôi đen rồi copy (Ctrl+C) mọi chữ hiển thị trong app.
    style.interaction.selectable_labels = true;
}

/// Hàng tiêu đề của panel bên: cao cố định để chữ và nút ✕ cùng canh giữa.
fn panel_header(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let row = Vec2::new(ui.available_width(), PANEL_HEADER_HEIGHT);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(row, layout, add_contents);
}

/// Khung của panel bên: lề trên bằng khoảng cách dưới tiêu đề.
fn side_frame(style: &egui::Style, pal: &Palette) -> egui::Frame {
    egui::Frame::side_top_panel(style)
        .inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 8,
            bottom: 2,
        })
        .fill(pal.card_bg)
}

/// Panel bên có bề rộng cố định: không kéo giãn được, nhưng vẫn kéo mép vào
/// trong (hoặc bấm đúp vào mép) để đóng. Mở lại bằng nút trên thanh trên.
fn fixed_side_panel(
    ui: &mut egui::Ui,
    panel: egui::Panel,
    width: f32,
    on_left: bool,
    open: &mut bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let was_open = *open;
    let area = ui.available_rect_before_wrap();
    let cursor_before = ui.ctx().output(|o| o.cursor_icon);
    panel
        .exact_size(width)
        .resizable(true)
        .drag_to_open(false)
        .show_collapsible(ui, open, add_contents);

    // Với `exact_size`, egui đóng panel ngay khi mép bị kéo vào vài px. Bỏ qua
    // cho đến khi kéo đủ xa để tránh đóng nhầm; bấm đúp thì đóng luôn.
    if was_open && !*open {
        let too_short = ui.input(|i| {
            !i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
                && i.pointer.interact_pos().is_some_and(|p| {
                    let dragged_to = if on_left {
                        p.x - area.left()
                    } else {
                        area.right() - p.x
                    };
                    dragged_to > width - PANEL_CLOSE_DRAG
                })
        });
        if too_short {
            *open = true;
        }
    }

    // egui coi bề rộng cố định là "chỉ nới ra được" nên vẽ con trỏ ngược chiều.
    let (outward, inward) = if on_left {
        (egui::CursorIcon::ResizeEast, egui::CursorIcon::ResizeWest)
    } else {
        (egui::CursorIcon::ResizeWest, egui::CursorIcon::ResizeEast)
    };
    let cursor = ui.ctx().output(|o| o.cursor_icon);
    if cursor != cursor_before && cursor == outward {
        ui.ctx().set_cursor_icon(inward);
    }
}

/// Nút đóng "✕" dạng biểu tượng: không viền, chỉ hiện nền vuông bo góc nhẹ khi
/// rê chuột (nút nhỏ mặc định có padding rộng nên viền thành hình
/// bầu dục trông rất kỳ).
fn close_button(ui: &mut egui::Ui, size: f32, pal: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hot = hover_progress(ui, &resp);
    if ui.is_rect_visible(rect) {
        if hot > 0.0 {
            // Nền bán trong suốt để hợp với mọi nền (thẻ, thông báo, panel).
            ui.painter()
                .rect_filled(rect, 6.0, pal.muted.gamma_multiply(0.16 * hot));
        }
        let color = pal.muted.lerp_to_gamma(pal.fg, hot);
        let c = rect.center();
        let r = (size * 0.18).round();
        let stroke = Stroke::new(1.6, color);
        ui.painter()
            .line_segment([c + Vec2::new(-r, -r), c + Vec2::new(r, r)], stroke);
        ui.painter()
            .line_segment([c + Vec2::new(-r, r), c + Vec2::new(r, -r)], stroke);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Hàng đầu của thẻ: nội dung bên trái, nút ✕ ở góc phải trên — mọi trạng thái
/// của thẻ dùng chung một cách bỏ khỏi danh sách. Trả về `true` khi bấm ✕.
fn card_header(ui: &mut egui::Ui, pal: &Palette, add_title: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut removed = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            removed = close_button(ui, 22.0, pal)
                .on_hover_text("Bỏ khỏi danh sách")
                .clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), add_title);
        });
    });
    removed
}

/// Nút nhỏ hình viên thuốc. `small()` của egui bỏ hết đệm trên/dưới nên viền
/// ôm sát chữ; đặt chiều cao tối thiểu để chữ có khoảng thở và nằm giữa.
fn pill_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(text)
        .small()
        .min_size(Vec2::new(0.0, PILL_HEIGHT))
}

/// Nút hành động chính (cam).
fn primary_button(text: &str, pal: &Palette) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).bold_font())
        .fill(pal.accent)
        .stroke(Stroke::new(1.0, pal.accent))
}

/// Nút phụ (nền thẻ, viền nhạt).
fn secondary_button(text: &str, pal: &Palette) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(pal.fg))
        .fill(pal.card_bg)
        .stroke(Stroke::new(1.0, pal.border))
}

/// Hành động của dải nút đáy trong khung nhập liệu.
#[derive(Clone, Copy, PartialEq)]
enum CompositeAction {
    /// Dán nội dung từ bộ nhớ tạm.
    Paste,
    /// Xoá toàn bộ nội dung ô nhập.
    Clear,
    /// Nhập danh sách link từ file `.txt`.
    ImportFile,
}

/// Kết quả vẽ khung nhập liệu liền khối.
struct CompositeInput {
    /// Response của ô gõ (focus, đặt con trỏ, menu ngữ cảnh).
    response: egui::Response,
    /// Vùng gõ đã cắt vào trong ScrollArea (dùng cho menu chuột phải).
    rect: egui::Rect,
    /// Nút nào ở dải đáy được bấm.
    action: Option<CompositeAction>,
}

/// Khung nhập liệu liền khối: ô gõ và dải nút đáy dính liền trong một khung
/// bo góc 10 px.
///
/// - Ô gõ không có viền/nền riêng, nằm chung trong khung hộp.
/// - Dải đáy có nền riêng (`footer_bg`) và đường ngăn 1 px mờ, cho thấy rõ
///   đây là thanh tiện ích nội bộ của ô nhập.
/// - Viền ngoài sáng lên màu nhấn `pal.accent` khi ô gõ được focus.
///
/// Nội dung thừa cuộn bên trong ô (ScrollArea giới hạn 1/5 chiều cao khả
/// dụng) thay vì tràn màn hình. `id_salt` riêng để không dùng chung offset
/// với ScrollArea danh sách thẻ bên dưới (cả hai là anh em trong cùng cột,
/// mặc định dùng chung id).
///
/// Khi egui đã thấy touch screen, TextEdit dùng Sense::click khi chưa có
/// focus nên click chỉ nhận focus mà không đặt con trỏ theo điểm click
/// (con trỏ cũ có thể nằm ngoài viewport này). Click-only sense thì tự đặt
/// con trỏ theo điểm click — kể cả khi đã có con trỏ cũ (vừa click lại sau
/// khi mất focus); double/triple click do egui tự chọn từ/dòng nên giữ nguyên.
fn composite_input_box(
    ui: &mut egui::Ui,
    text: &mut String,
    hint: Option<RichText>,
    pal: &Palette,
) -> CompositeInput {
    let pad_x = INPUT_BOX_PAD_X;
    let pad_top = INPUT_BOX_PAD_TOP;
    let box_w = ui.available_width();
    let text_w = (box_w - 2.0 * pad_x).max(40.0);
    // Cao vùng gõ co giãn theo cửa sổ nhưng luôn đủ 3 dòng.
    let text_h = (ui.available_height() / 5.0).clamp(76.0, 150.0);

    // Nền hộp, nền dải đáy, đường ngăn và viền ngoài: đặt chỗ trống trước
    // rồi điền hình sau, để nội dung nằm đè lên nền hộp.
    let fill_idx = ui.painter().add(egui::Shape::Noop);
    let footer_idx = ui.painter().add(egui::Shape::Noop);
    let sep_idx = ui.painter().add(egui::Shape::Noop);
    let border_idx = ui.painter().add(egui::Shape::Noop);

    let origin = ui.available_rect_before_wrap().min;
    let text_rect = Rect::from_min_size(
        origin + Vec2::new(pad_x, pad_top),
        Vec2::new(text_w, text_h),
    );

    // Ô gõ: TextEdit không viền/nền riêng, cuộn bên trong khung hộp.
    let mut edit_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("url_input_area")
            .max_rect(text_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let area = egui::ScrollArea::vertical()
        .id_salt("url_input_scroll")
        .max_height(text_h)
        .show(&mut edit_ui, |ui| {
            let mut edit = egui::TextEdit::multiline(text)
                .id_salt("url_input_edit")
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY)
                .desired_rows(3);
            if let Some(hint) = hint {
                edit = edit.hint_text(hint);
            }
            let (edit_out, _) = edit.show_returning_text(ui);
            let resp = &edit_out.response;
            if resp.clicked()
                && !resp.sense.senses_drag()
                && !resp.double_clicked()
                && !resp.triple_clicked()
            {
                if let Some(pos) = resp.interact_pointer_pos() {
                    // Cùng công thức egui dùng cho click thường:
                    // inner_rect.min chính là text_clip_rect.min.
                    let ccursor = edit_out.galley.cursor_from_pos(
                        pos - edit_out.text_clip_rect.min
                            + egui::vec2(edit_out.galley.rect.left(), 0.0),
                    );
                    let mut state = edit_out.state.clone();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                    state.store(ui.ctx(), resp.id);
                }
            }
            edit_out
        });
    let edit_resp = area.inner.response.response;
    // Rect response của TextEdit tràn quá viewport khi nội dung dài:
    // giao với viewport của ScrollArea để menu chuột phải (url_context_menu)
    // không mở khi bấm vào thẻ/nút nằm dưới ô nhập.
    let edit_rect = edit_resp.rect.intersect(area.inner_rect);

    // Vùng gõ co theo nội dung (tối đa `text_h`), nên chiều cao thật của nó
    // mới biết được sau khi vẽ xong ô gõ.
    let text_h_used = text_h.min(area.content_size.y).max(1.0);
    let footer_top = text_rect.min.y + text_h_used;
    let footer_rect = Rect::from_min_size(
        pos2(text_rect.min.x, footer_top),
        Vec2::new(text_w, INPUT_FOOTER_H),
    );
    let mut footer_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("url_input_footer")
            .max_rect(footer_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    // Cột giữa hẹp (panel "Đã tải" kéo rộng + Cài đặt ở cửa sổ tối thiểu)
    // không đủ chỗ cho cả ba nhãn đầy đủ: rút gọn nhãn, tooltip vẫn đủ nghĩa.
    let compact = text_w < 285.0;
    let (paste_label, import_label, clear_label) = if compact {
        ("Dán", "File .txt", "Xoá")
    } else {
        ("Dán link", "Nhập file .txt", "✕  Xoá hết")
    };
    let mut action = None;
    if footer_button(&mut footer_ui, paste_label, true, pal.accent_soft, None, pal)
        .on_hover_text("Dán từ bộ nhớ tạm và tự lấy thông tin")
        .clicked()
    {
        action = Some(CompositeAction::Paste);
    }
    if footer_button(&mut footer_ui, import_label, true, pal.accent_soft, None, pal)
        .on_hover_text("Thêm danh sách link từ file .txt (mỗi dòng một link)")
        .clicked()
    {
        action = Some(CompositeAction::ImportFile);
    }
    footer_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if footer_button(ui, clear_label, !text.is_empty(), pal.error_soft, Some(pal.error), pal)
            .on_hover_text("Xoá toàn bộ nội dung ô nhập")
            .clicked()
        {
            action = Some(CompositeAction::Clear);
        }
    });

    // Viền ngoài sáng lên màu nhấn khi ô gó đang có focus.
    let border = if edit_resp.has_focus() {
        pal.accent
    } else {
        pal.border
    };
    let box_rect = Rect::from_min_max(
        pos2(origin.x, text_rect.min.y - pad_top),
        pos2(origin.x + box_w, footer_rect.max.y),
    );
    ui.painter().set(
        fill_idx,
        egui::Shape::rect_filled(box_rect, INPUT_BOX_RADIUS, pal.input_bg),
    );
    ui.painter().set(
        footer_idx,
        egui::Shape::rect_filled(
            Rect::from_min_max(pos2(box_rect.min.x, footer_top), box_rect.max),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: INPUT_BOX_RADIUS as u8,
                se: INPUT_BOX_RADIUS as u8,
            },
            pal.footer_bg,
        ),
    );
    ui.painter().set(
        sep_idx,
        egui::Shape::hline(
            box_rect.x_range(),
            footer_top,
            Stroke::new(1.0, pal.border),
        ),
    );
    ui.painter().set(
        border_idx,
        egui::Shape::rect_stroke(
            box_rect,
            INPUT_BOX_RADIUS,
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        ),
    );

    // Đẩy con trỏ xuống dưới khung để các widget sau nằm bên dưới hộp.
    ui.advance_cursor_after_rect(Rect::from_min_max(text_rect.min, footer_rect.max));

    CompositeInput {
        response: edit_resp,
        rect: edit_rect,
        action,
    }
}

/// Nút trong dải đáy: chữ nhỏ, nền trong suốt không viền để không tranh chấp
/// với nút "Lấy thông tin" bên dưới; chỉ hiện nền nhạt khi rê chuột.
///
/// `enabled = false` (chỉ nút Xoá khi ô trống): làm mờ chữ, không có hiệu ứng
/// rê chuột và không bấm được. `hover_fg` đổi màu chữ khi rê chuột (nút Xoá
/// chuyển sang tông đỏ); `None` thì chữ giữ nguyên `pal.fg`.
fn footer_button(
    ui: &mut egui::Ui,
    text: &str,
    enabled: bool,
    hover_bg: Color32,
    hover_fg: Option<Color32>,
    pal: &Palette,
) -> egui::Response {
    let font = egui::FontId::new(SIZE_SECONDARY, egui::FontFamily::Proportional);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let pad = Vec2::new(9.0, 5.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(galley.size() + pad * 2.0, sense);
    if ui.is_rect_visible(rect) {
        if enabled {
            let hot = hover_progress(ui, &resp);
            if hot > 0.0 {
                ui.painter()
                    .rect_filled(rect, 6.0, pal.footer_bg.lerp_to_gamma(hover_bg, hot));
            }
            let fg = hover_fg.map_or(pal.fg, |c| pal.fg.lerp_to_gamma(c, hot));
            ui.painter()
                .galley_with_override_text_color(rect.left_top() + pad, galley, fg);
        } else {
            ui.painter().galley_with_override_text_color(
                rect.left_top() + pad,
                galley,
                pal.muted.gamma_multiply(0.55),
            );
        }
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Nút bật/tắt panel "Đã tải" — đặt ở mép trái của thanh trên, ngay trên
/// panel mà nó điều khiển.
///
/// - Icon sidebar vector 14×12 px: cột trái bên trong được tô đặc bằng
///   `pal.accent` khi panel đang mở, rỗng khi panel đang ẩn.
/// - Panel đang mở: nền lún (trầm dịu), chữ `pal.fg`, badge số lượng trung
///   tính (`card_bg` + `muted`) — điềm tĩnh vì panel đã hiện ngay bên dưới.
/// - Panel đang ẩn: nền nổi (`card_bg`); nếu còn file đã tải thì badge chuyển
///   sang nền cam nhạt `pal.accent_soft` + chữ đậm `pal.chip_selected_fg` để
///   nhắc khéo người dùng.
///
/// `egui::Button::fill` ghi đè trọn vẹn hiệu ứng hover mặc định của egui,
/// nên nút này được vẽ tay để có được hiệu ứng mượt giống phần chip và nút
/// gạt MP4/MP3.
fn history_toggle_button(
    ui: &mut egui::Ui,
    shown: bool,
    count: usize,
    pal: &Palette,
) -> egui::Response {
    let open_t = ui.ctx().animate_bool_with_time(
        egui::Id::unique("history_button_anim"),
        shown,
        motion_time(ui, MOTION_TIME),
    );
    let font = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(14.0));
    let label_galley = ui
        .painter()
        .layout_no_wrap("Đã tải".to_owned(), font, Color32::PLACEHOLDER);
    // Số đo badge luôn dùng font đậm để bề rộng không nhảy khi đổi trạng
    // thái; chữ vẽ thì theo trạng thái (đậm khi panel đang ẩn — dùng lại
    // đúng galley đã đo, không layout lần hai; không có file thì không đo).
    let badge_measure = (count > 0).then(|| {
        ui.painter().layout_no_wrap(
            count.to_string(),
            egui::FontId::new(SIZE_SECONDARY, bold_family()),
            Color32::PLACEHOLDER,
        )
    });
    let badge_w = badge_measure.as_ref().map_or(0.0, |g| g.size().x + 12.0);
    let badge_h = badge_measure.as_ref().map_or(0.0, |g| (g.size().y + 4.0).max(18.0));
    let badge_galley = if shown {
        (count > 0).then(|| {
            ui.painter().layout_no_wrap(
                count.to_string(),
                egui::FontId::new(SIZE_SECONDARY, egui::FontFamily::Proportional),
                Color32::PLACEHOLDER,
            )
        })
    } else {
        badge_measure
    };

    let icon_size = Vec2::new(14.0, 12.0);
    let gap = 6.0;
    let pad = Vec2::new(9.0, 6.0);
    let width = pad.x * 2.0
        + icon_size.x
        + gap
        + label_galley.size().x
        + if count > 0 { gap + badge_w } else { 0.0 };
    // Cao bằng nút "Cài đặt" (chữ + đệm nút mặc định) để hai viền đều nhau.
    let height = (label_galley.size().y + ui.spacing().button_padding.y * 2.0)
        .max(icon_size.y.max(badge_h) + pad.y * 2.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    let hot = hover_progress(ui, &resp);
    if !ui.is_rect_visible(rect) {
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    // Nền: panel đang mở thì lún xuống, panel đang ẩn thì nổi lên.
    let base_bg = pal.card_bg.lerp_to_gamma(pal.chip_bg, open_t);
    let hot_target = pal.accent_soft.lerp_to_gamma(pal.border, open_t);
    let bg = base_bg.lerp_to_gamma(hot_target, hot);
    // Viền cùng kiểu nút "Cài đặt": xám khi panel ẩn, cam khi panel mở.
    ui.painter().rect(
        rect,
        8.0,
        bg,
        Stroke::new(1.0, pal.border.lerp_to_gamma(pal.accent, open_t)),
        egui::StrokeKind::Inside,
    );

    let icon_rect = Rect::from_min_size(
        pos2(rect.min.x + pad.x, rect.center().y - icon_size.y / 2.0),
        icon_size,
    );
    let column_rect = Rect::from_min_max(
        icon_rect.min,
        pos2(icon_rect.min.x + 4.0, icon_rect.max.y),
    );
    ui.painter().rect_filled(
        column_rect,
        egui::CornerRadius {
            nw: 2,
            ne: 0,
            sw: 2,
            se: 0,
        },
        bg.lerp_to_gamma(pal.accent, open_t),
    );
    let icon_line = pal.muted.lerp_to_gamma(pal.accent, open_t);
    ui.painter().rect_stroke(
        icon_rect,
        3.0,
        Stroke::new(1.0, icon_line),
        egui::StrokeKind::Inside,
    );
    ui.painter().vline(
        icon_rect.min.x + 4.0,
        icon_rect.y_range(),
        Stroke::new(1.0, icon_line),
    );

    ui.painter().galley_with_override_text_color(
        pos2(
            icon_rect.max.x + gap,
            rect.center().y - label_galley.size().y / 2.0,
        ),
        label_galley,
        pal.fg,
    );

    // Badge số lượng: trung tính khi panel mở, cam nhạt khi panel đang ẩn.
    if let Some(badge_galley) = badge_galley {
        let badge_rect = Rect::from_min_size(
            pos2(
                rect.max.x - pad.x - badge_w,
                rect.center().y - badge_h / 2.0,
            ),
            Vec2::new(badge_w, badge_h),
        );
        ui.painter().rect_filled(
            badge_rect,
            9.0,
            pal.accent_soft.lerp_to_gamma(pal.card_bg, open_t),
        );
        ui.painter().galley_with_override_text_color(
            badge_rect.left_top()
                + Vec2::new(
                    (badge_rect.width() - badge_galley.size().x) / 2.0,
                    (badge_rect.height() - badge_galley.size().y) / 2.0,
                ),
            badge_galley,
            pal.chip_selected_fg.lerp_to_gamma(pal.muted, open_t),
        );
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Nút gạt hai lựa chọn liền khối (MP4 | MP3): một khung viền bo góc, mục đang
/// chọn tô nền đậm. Trả về `true` nếu người dùng đổi lựa chọn.
fn segmented_toggle(
    ui: &mut egui::Ui,
    mode: &mut FormatMode,
    audio_label: &str,
    size: Vec2,
    pal: &Palette,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let radius = 8u8;
    let painter = ui.painter_at(rect.expand(1.0));
    painter.rect(
        rect,
        radius,
        pal.card_bg,
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );

    let options = [
        (FormatMode::Video, "MP4", "Tải video".to_string()),
        (
            FormatMode::Audio,
            audio_label,
            format!("Chỉ tải âm thanh ({audio_label})"),
        ),
    ];
    let half = rect.width() / 2.0;
    let mut changed = false;

    // Bắt sự kiện trước rồi mới vẽ, để khối nền trượt theo lựa chọn mới ngay
    // trong khung hình bấm chuột.
    let mut segments = Vec::with_capacity(2);
    for (i, (value, label, tip)) in options.into_iter().enumerate() {
        let seg = egui::Rect::from_min_size(
            rect.min + Vec2::new(half * i as f32, 0.0),
            Vec2::new(half, rect.height()),
        );
        let resp = ui
            .interact(seg, ui.scope_id().with(("format_toggle", i)), egui::Sense::click())
            .on_hover_text(tip)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() && *mode != value {
            *mode = value;
            changed = true;
        }
        segments.push((seg, value, label, resp));
    }

    // Khối nền đậm trượt giữa hai nửa: 0.0 = MP4, 1.0 = âm thanh.
    let target = if *mode == FormatMode::Video { 0.0 } else { 1.0 };
    let pos = ui.ctx().animate_value_with_time(
        ui.scope_id().with("format_toggle_slide"),
        target,
        motion_time(ui, 0.2),
    );
    let pos = egui::emath::easing::cubic_in_out(pos.clamp(0.0, 1.0));
    let thumb = egui::Rect::from_min_size(
        rect.min + Vec2::new(half * pos, 0.0),
        Vec2::new(half, rect.height()),
    );
    // Chỉ bo góc phía ngoài để hai nửa khớp liền nhau; góc chuyển dần khi trượt.
    let outer = |t: f32| (radius as f32 * t).round() as u8;
    let corners = egui::CornerRadius {
        nw: outer(1.0 - pos),
        sw: outer(1.0 - pos),
        ne: outer(pos),
        se: outer(pos),
    };

    for (i, (seg, _value, label, resp)) in segments.into_iter().enumerate() {
        // Mức "đang được chọn" của nửa này, theo vị trí khối nền.
        let selected_t = if i == 0 { 1.0 - pos } else { pos };
        let hover = hover_progress(ui, &resp) * (1.0 - selected_t);
        if hover > 0.0 {
            painter.rect_filled(seg.shrink(3.0), 6, pal.chip_bg.gamma_multiply(hover));
        }
        if i == 0 {
            painter.rect_filled(thumb, corners, pal.strong_bg);
        }
        let idle = pal.muted.lerp_to_gamma(pal.fg, hover);
        let color = idle.lerp_to_gamma(pal.strong_fg, selected_t);
        painter.text(
            seg.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::new(13.0, bold_family()),
            color,
        );
        if resp.has_focus() {
            painter.rect_stroke(
                seg.shrink(2.0),
                6,
                Stroke::new(1.5, pal.accent),
                egui::StrokeKind::Inside,
            );
        }
    }
    changed
}

/// Chữ gợi ý (placeholder) mờ, có "VD:" ở đầu để không nhầm với giá trị đã điền.
fn example_hint(example: &str, pal: &Palette) -> RichText {
    RichText::new(format!("VD: {example}")).color(pal.placeholder)
}

/// ComboBox chọn một giá trị enum. Trả về giá trị mới nếu người dùng chọn.
fn enum_combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: &str,
    current: T,
    options: &[T],
    label: impl Fn(T) -> &'static str,
) -> Option<T> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(salt)
        .width(ui.available_width())
        .selected_text(label(current))
        .show_ui(ui, |ui| {
            for &option in options {
                if ui.selectable_label(option == current, label(option)).clicked() {
                    picked = Some(option);
                }
            }
        });
    picked
}

/// Nhãn của một cài đặt: đậm hơn chú thích và có khoảng thở phía trên để
/// không dính vào chú thích của cài đặt trước.
fn setting_label(ui: &mut egui::Ui, text: &str, pal: &Palette) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).color(pal.fg).size(13.5).bold_font());
}

/// Chú thích ngay dưới control của cài đặt: nhỏ, mờ và sát control.
fn setting_hint(ui: &mut egui::Ui, text: impl Into<String>, pal: &Palette) {
    ui.add_space(2.0);
    ui.label(RichText::new(text).color(pal.muted).size(SIZE_SECONDARY));
}

/// Hộp kiểm dùng nền sáng thay cho màu tay cầm thanh cuộn
/// (`widgets.*.bg_fill`) để không bị xám đậm trên giao diện sáng.
fn checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    text: impl Into<egui::WidgetText>,
    pal: &Palette,
) -> egui::Response {
    ui.scope(|ui| {
        if !ui.visuals().dark_mode {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.bg_fill = pal.input_bg;
            widgets.inactive.bg_stroke = Stroke::new(1.0, pal.placeholder);
            widgets.hovered.bg_fill = pal.chip_bg;
            widgets.active.bg_fill = pal.border;
        }
        ui.checkbox(checked, text)
    })
    .inner
}

/// Ô nhập một dòng.
///
/// Trả về `Response` để người gọi tự quyết định khi nào áp dụng (ví dụ chỉ
/// dò lại công cụ khi người dùng rời ô nhập, tránh chạy lại mỗi ký tự).
fn text_field(ui: &mut egui::Ui, value: &mut String, hint: &str, pal: &Palette) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .hint_text(example_hint(hint, pal)),
    )
}

/// Những thay đổi phát sinh khi vẽ panel Cài đặt, áp dụng sau khi vẽ xong.
#[derive(Default)]
struct SettingsDelta {
    /// Có cài đặt nào đổi → lưu file và đồng bộ tuỳ chọn tải xuống.
    changed: bool,
    /// Đường dẫn công cụ hoặc kênh cập nhật đổi → dò lại yt-dlp/ffmpeg.
    tools_changed: bool,
    /// Codec video đổi → lấy lại thông tin các thẻ chưa tải.
    codec_changed: bool,
}

/// Kết quả thao tác trên ô đường dẫn (xem [`path_field`]).
struct PathEdit {
    /// Nội dung vừa bị sửa (gõ hoặc chọn file).
    changed: bool,
    /// Người dùng đã "chốt" giá trị: rời ô nhập hoặc chọn file xong.
    committed: bool,
}

/// Đuôi file chọn cho yt-dlp/ffmpeg: chỉ lọc `.exe` trên Windows (nơi khác không có đuôi).
#[cfg(windows)]
const EXE_EXT: &[&str] = &["exe"];
#[cfg(not(windows))]
const EXE_EXT: &[&str] = &[];

/// Một nhóm cài đặt có thể thu gọn. Mọi nhóm dùng chung hàm này để khoảng cách
/// giữa các nhóm luôn như nhau.
///
/// `force_open`: `Some(true)` mở nhóm ngay khung hình này (người dùng vẫn
/// đóng lại được ở khung sau), `None` giữ nguyên trạng thái hiện tại.
fn settings_section(
    ui: &mut egui::Ui,
    title: &str,
    color: Color32,
    default_open: bool,
    force_open: Option<bool>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new(title).bold_font().color(color))
        .default_open(default_open)
        .open(force_open)
        .show(ui, |ui| add_contents(ui));
}

/// Ô nhập một dòng gắn trực tiếp với một cài đặt `Option<String>`.
fn opt_text_field(
    ui: &mut egui::Ui,
    value: &mut Option<String>,
    hint: &str,
    pal: &Palette,
) -> egui::Response {
    let mut text = value.clone().unwrap_or_default();
    let resp = text_field(ui, &mut text, hint, pal);
    if resp.changed() {
        *value = Some(text);
    }
    resp
}

/// Ô nhập đường dẫn kèm nút "Chọn file…".
///
/// `exts` rỗng nghĩa là không lọc theo đuôi file.
fn path_field(
    ui: &mut egui::Ui,
    value: &mut Option<String>,
    hint: &str,
    filter_name: &str,
    exts: &[&str],
    pal: &Palette,
) -> PathEdit {
    let mut text = value.clone().unwrap_or_default();
    let resp = text_field(ui, &mut text, hint, pal);
    let mut edit = PathEdit {
        changed: resp.changed(),
        committed: resp.lost_focus(),
    };
    if ui.add(pill_button("Chọn file…")).clicked() {
        let mut dialog = rfd::FileDialog::new();
        if !exts.is_empty() {
            dialog = dialog.add_filter(filter_name, exts);
        }
        if let Some(path) = dialog.pick_file() {
            text = path.to_string_lossy().to_string();
            edit.changed = true;
            edit.committed = true;
        }
    }
    if edit.changed {
        *value = Some(text);
    }
    edit
}

/// Chuẩn hoá giới hạn tốc độ: chỉ có số (ví dụ "2") thì hiểu là MB/giây.
///
/// yt-dlp hiểu số trần là byte/giây, nên "2" sẽ chậm như rùa. Ô nhập ghi rõ
/// đơn vị là MB/giây nên tự thêm hậu tố "M" cho người dùng.
fn normalize_rate_limit(value: Option<String>) -> Option<String> {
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

/// Hiển thị một đường dẫn: rút gọn ở giữa, đầy đủ khi rê chuột.
fn path_line(ui: &mut egui::Ui, path: &Path, pal: &Palette) {
    let full = path.to_string_lossy().to_string();
    let short = paths::shorten_path(path);
    let resp = ui.label(RichText::new(short).color(pal.muted).size(SIZE_SECONDARY));
    resp.on_hover_text(full);
}

/// Nhãn của một chip chất lượng: "1080p60 · ~45 MB".
fn format_label(format: &info::FormatOption) -> String {
    match format.size_bytes {
        Some(size) => format!("{} · ~{}", format.label, format_bytes_short(size as f64)),
        None => format.label.clone(),
    }
}

/// Khoá duy nhất cho chip chất lượng của một thẻ.
///
/// `card_uid` là mã riêng của thẻ (xem [`Card::uid`]). Bắt buộc phải khác nhau
/// giữa các thẻ: egui lưu vị trí bấm theo id, nên hai chip cùng id ở hai thẻ
/// khác nhau sẽ chồng lên nhau — chỉ thẻ vẽ sau cùng mới bấm được.
fn quality_chip_id(scope: egui::Id, card_uid: u64, index: usize) -> egui::Id {
    scope.with(("quality_chip", card_uid, index))
}

/// Vẽ một hàng chip tự xuống dòng khi hẹp, trả về chỉ số chip được bấm.
///
/// `card_uid` dùng để mỗi chip có id riêng (xem [`quality_chip_id`]).
fn chip_flow(
    ui: &mut egui::Ui,
    items: &[(String, bool)],
    card_uid: u64,
    pal: &Palette,
) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let avail = ui.available_width();
    let font = egui::FontId::proportional(SIZE_SECONDARY);
    let pad = egui::vec2(10.0, 5.0);
    let gap = 6.0;

    // Gốc đặt chip là vị trí con trỏ hiện tại (không phải min_rect của ui,
    // vì min_rect là bao của các widget đã thêm và sẽ đè chip lên tiêu đề).
    let origin = ui.cursor().min;
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut row_h = 0.0f32;
    let mut clicked = None;

    for (i, (label, selected)) in items.iter().enumerate() {
        let chip_id = quality_chip_id(ui.scope_id(), card_uid, i);
        // Mức "được chọn" chuyển dần để màu chip đổi mượt khi bấm.
        let sel = ui.ctx().animate_bool_with_time(
            chip_id.with("selected_anim"),
            *selected,
            motion_time(ui, 0.15),
        );
        let color = pal.chip_fg.lerp_to_gamma(pal.chip_selected_fg, sel);
        let galley = ui.painter().layout_no_wrap(label.clone(), font.clone(), color);
        let size = galley.size() + pad * 2.0;

        if x > 0.0 && x + size.x > avail {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }

        let rect = egui::Rect::from_min_size(origin + egui::vec2(x, y), size);
        let response = ui
            .interact(rect, chip_id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            clicked = Some(i);
        }
        let hover = hover_progress(ui, &response);
        if ui.is_rect_visible(rect) {
            let bg = pal.chip_bg.lerp_to_gamma(pal.chip_selected_bg, sel);
            // Rê chuột vào chip chưa chọn: viền ấm dần lên màu nhấn.
            let border = pal
                .chip_border
                .lerp_to_gamma(pal.chip_selected_border, sel.max(hover * 0.6));
            ui.painter().rect(
                rect,
                10.0,
                bg,
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
            ui.painter().galley(rect.left_top() + pad, galley, color);
        }

        x += size.x + gap;
        row_h = row_h.max(size.y);
    }

    ui.allocate_space(egui::vec2(avail, y + row_h));
    clicked
}

/// Dòng trạng thái của phiên tải: giai đoạn · đã tải/tổng · tốc độ · ETA.
fn status_line(job: &JobView) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(job.phase_label.to_string());

    if job.total > 0 {
        parts.push(format!(
            "{} / {}",
            format_bytes(job.downloaded as f64),
            format_bytes(job.total as f64)
        ));
    }
    if job.speed > 0.0 {
        parts.push(format!("{}/s", format_bytes(job.speed)));
    }
    let eta = format_eta(job.eta);
    if !eta.is_empty() {
        parts.push(eta);
    }
    parts.join(" · ")
}

fn format_eta(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    if seconds < 60 {
        format!("còn {seconds}s")
    } else if seconds < 3600 {
        format!("còn {} phút", seconds / 60)
    } else {
        format!("còn {} giờ {} phút", seconds / 3600, (seconds % 3600) / 60)
    }
}

/// Claim quyền cài một công cụ: chỉ đặt Working và trả true nếu chưa ai cài.
/// Hai đợt cài song song cùng ghi một file tạm `.new` sẽ hỏng file.
fn try_begin_install(tools: &Arc<Mutex<ToolState>>, tool: Tool) -> bool {
    let Ok(mut t) = tools.lock() else {
        return false;
    };
    let parts = tool_parts(&mut t, tool);
    if matches!(&*parts.status, ToolStatus::Working(_, _)) {
        return false;
    }
    *parts.status = ToolStatus::Working(0, 0);
    true
}

fn set_status(tools: &Arc<Mutex<ToolState>>, tool: Tool, status: ToolStatus) {
    if let Ok(mut t) = tools.lock() {
        *tool_parts(&mut t, tool).status = status;
    }
}

/// Tải bản mới nhất của một công cụ, chuyển tiến trình tải vào `ToolState`.
///
/// Trả về phiên bản sau khi cài (yt-dlp, Deno) hoặc chuỗi rỗng (ffmpeg).
async fn install_with_progress(
    tools: &Arc<Mutex<ToolState>>,
    tool: Tool,
    channel: UpdateChannel,
) -> anyhow::Result<String> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
    let tools2 = Arc::clone(tools);
    let forwarder = tokio::spawn(async move {
        while let Some((done, total)) = rx.recv().await {
            set_status(&tools2, tool, ToolStatus::Working(done, total));
        }
    });
    let result = tool.install(channel, Some(&tx)).await;
    // Phải đóng kênh trước khi chờ: còn giữ `tx` thì `rx.recv()` không bao giờ
    // trả về None, tác vụ treo mãi. Đây là lỗi khiến lần đầu mở app yt-dlp
    // không hiện phiên bản và ffmpeg đứng "Đang kiểm tra…" mãi.
    drop(tx);
    let _ = forwarder.await;
    result
}

fn finish_ytdlp_install(tools: &Arc<Mutex<ToolState>>, result: anyhow::Result<String>) {
    if let Ok(mut t) = tools.lock() {
        match result {
            Ok(version) => {
                t.ytdlp_path = Some(ytdlp::managed_path());
                t.ytdlp_version = Some(version);
                t.ytdlp_status = ToolStatus::Ready;
                t.ytdlp_update = UpdateCheck::UpToDate;
            }
            Err(e) => t.ytdlp_status = ToolStatus::Failed(e.to_string()),
        }
    }
}

/// App tự cài được ffmpeg không: chỉ trên Windows và khi người dùng không đặt
/// đường dẫn riêng.
fn can_install_ffmpeg(custom_path: &Option<String>) -> bool {
    cfg!(target_os = "windows") && !has_custom_tool_path(Tool::Ffmpeg, &None, custom_path)
}

/// Cài ffmpeg và cập nhật trạng thái. Gọi sau khi `try_begin_install` thành công.
async fn run_ffmpeg_install(tools: &Arc<Mutex<ToolState>>, manager: &JobManager) {
    let result = install_with_progress(tools, Tool::Ffmpeg, UpdateChannel::Stable).await;
    let path = ffmpeg::managed_path();
    let version = match result {
        Ok(_) => ffmpeg::version(&path).await.ok(),
        Err(_) => None,
    };
    if let Ok(mut t) = tools.lock() {
        match result {
            Ok(_) => {
                t.ffmpeg_path = Some(path);
                t.ffmpeg_version = version;
                t.ffmpeg_status = ToolStatus::Ready;
                t.ffmpeg_update = UpdateCheck::UpToDate;
            }
            Err(e) => t.ffmpeg_status = ToolStatus::Failed(e.to_string()),
        }
    }
    sync_manager_tools(tools, manager);
}

/// Báo đường dẫn công cụ hiện tại cho bộ quản lý tải (giữ nguyên thư mục lưu).
fn sync_manager_tools(tools: &Arc<Mutex<ToolState>>, manager: &JobManager) {
    // Giữ khoá trong lúc cập nhật để hai tác vụ (yt-dlp, ffmpeg) xong cùng lúc
    // không ghi đè nhau bằng dữ liệu cũ.
    if let Ok(t) = tools.lock() {
        manager.set_tools(
            t.ytdlp_path.clone().unwrap_or_else(ytdlp::managed_path),
            t.ffmpeg_path.clone(),
        );
        manager.set_ytdlp_version(t.ytdlp_version.clone());
    }
}

/// `latest` có mới hơn `current` không. Không đọc được bản hiện tại → coi là có.
fn is_newer_version(latest: &str, current: &str) -> bool {
    let cur = crate::download::version_numbers(current);
    if cur.is_empty() {
        return true;
    }
    crate::download::version_numbers(latest) > cur
}

/// Chạy các future từ `make` với tối đa `limit` future cùng lúc.
/// Khi `cancel` bật, dừng nạp việc mới và bỏ các task đang chờ (kết quả đã xong giữ lại một phần).
async fn run_with_concurrency<I, F, Fut, T>(
    items: I,
    limit: usize,
    cancel: &AtomicBool,
    mut make: F,
) -> Vec<T>
where
    I: IntoIterator,
    F: FnMut(I::Item) -> Fut,
    Fut: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let mut iter = items.into_iter();
    let mut set: JoinSet<T> = JoinSet::new();
    let mut out = Vec::new();
    for _ in 0..limit.max(1) {
        if cancel.load(Ordering::Relaxed) {
            return out;
        }
        match iter.next() {
            Some(item) => {
                set.spawn(make(item));
            }
            None => break,
        }
    }
    // Chờ theo nhịp ngắn để thấy cờ huỷ ngay cả khi mọi task đang treo
    // (task kẹt mạng giữ đợt fetch tới timeout 120 giây nếu chỉ chờ join_next).
    while !set.is_empty() {
        tokio::select! {
            res = set.join_next() => {
                if let Some(Ok(value)) = res {
                    out.push(value);
                }
                if cancel.load(Ordering::Relaxed) {
                    set.abort_all();
                    break;
                }
                if let Some(item) = iter.next() {
                    set.spawn(make(item));
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => {
                if cancel.load(Ordering::Relaxed) {
                    set.abort_all();
                    break;
                }
            }
        }
    }
    out
}

/// Tách danh sách mục tiêu lấy thông tin thành phần được dò (đầu danh sách,
/// tối đa `cap`) và phần bị bỏ qua vì vượt giới hạn.
fn split_probe_targets(targets: Vec<String>, cap: usize) -> (Vec<String>, Vec<String>) {
    let mut iter = targets.into_iter();
    let probe: Vec<String> = iter.by_ref().take(cap).collect();
    let skipped: Vec<String> = iter.collect();
    (probe, skipped)
}

/// Dò mỗi URL xem là video đơn hay playlist/kênh (tối đa 4 lệnh cùng lúc).
///
/// Nhờ hỏi trực tiếp yt-dlp nên nhận diện được cả kênh YouTube, album
/// SoundCloud hay trang cá nhân — không chỉ URL có `list=`.
async fn resolve_targets(
    ytdlp: &Path,
    urls: &[String],
    opts: info::FetchOptions,
    mode: PlaylistMode,
    cancel: &AtomicBool,
) -> Vec<(String, Result<info::Probe, String>)> {
    let ytdlp = ytdlp.to_path_buf();
    run_with_concurrency(urls.iter().cloned(), FETCH_CONCURRENCY, cancel, |url| {
        let ytdlp = ytdlp.clone();
        let mut opts = opts.clone();
        opts.single = wants_single_video(&url, mode);
        async move {
            let result = info::probe(&ytdlp, &url, &opts)
                .await
                .map_err(|e| e.to_string());
            (url, result)
        }
    })
    .await
}

/// Theo chế độ playlist, URL này cần lấy đúng một video hay bung toàn bộ.
fn wants_single_video(url: &str, mode: PlaylistMode) -> bool {
    match mode {
        PlaylistMode::Single => true,
        PlaylistMode::Full => false,
        // "Tự động": URL có mã video → lấy đúng video đó; còn lại (kênh,
        // album, playlist thuần) → bung toàn bộ danh sách.
        PlaylistMode::Auto => has_video_id(url),
    }
}

/// URL có chứa mã video không (`watch?v=…`, `/shorts/…`, `/live/…`).
fn has_video_id(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if lower.contains("/shorts/") || lower.contains("/live/") || lower.contains("/embed/") {
        return true;
    }
    match url.split_once('?') {
        Some((_, query)) => query.split('&').any(|pair| {
            pair.split_once('=')
                .map(|(key, value)| key.eq_ignore_ascii_case("v") && !value.is_empty())
                .unwrap_or(false)
        }),
        None => false,
    }
}

/// Nhãn nút tải hàng loạt theo chế độ đang chọn.
fn batch_download_label(mode: FormatMode, audio: AudioFormat, count: usize) -> String {
    match mode {
        FormatMode::Video => format!("⬇  Tải {count} video đã chọn"),
        FormatMode::Audio => format!(
            "⬇  Tải âm thanh {} ({count} mục đã chọn)",
            audio.short_label()
        ),
    }
}

/// Chế độ "Tự động" gặp link vừa có mã video vừa có playlist
/// (`watch?v=…&list=…`): lấy một video, nhưng nên hỏi có lấy cả danh sách không.
fn should_offer_playlist(url: &str, mode: PlaylistMode) -> bool {
    mode == PlaylistMode::Auto
        && has_video_id(url)
        && url.split_once('?').is_some_and(|(_, query)| {
            let query = query.split('#').next().unwrap_or_default();
            query.split('&').any(|pair| {
                pair.split_once('=')
                    .is_some_and(|(key, value)| key == "list" && !value.is_empty())
            })
        })
}

/// Tải ảnh thumbnail và lưu vào cache để thẻ video hiển thị.
/// URL thumbnail do nguồn bên ngoài cấp: đọc theo chunk và bỏ nếu quá 5 MB,
/// không nạp toàn bộ thân trả lời vào RAM.
/// Giới hạn số ảnh trong bộ nhớ đệm thumbnail. Vượt quá thì bỏ bớt
/// ảnh dùng ít nhất trước (ảnh nào cũng tải lại được khi cần).
fn trim_thumb_cache(
    cache: &mut ThumbCacheInner,
    cap_entries: usize,
    cap_bytes: usize,
) -> Vec<String> {
    let mut total: usize = cache.map.values().map(|b| b.len()).sum();
    let mut evicted = Vec::new();
    while cache.len() > cap_entries || total > cap_bytes {
        let Some(key) = cache.order.pop_front() else {
            break;
        };
        if let Some(v) = cache.map.remove(&key) {
            total -= v.len();
            evicted.push(key);
        }
    }
    evicted
}

/// URL này tới lượt thử tải thumbnail lại chưa: chưa lỗi bao giờ hoặc đã
/// hết thời gian chờ. Mục hết chờ bị gỡ khỏi danh sách lỗi luôn.
fn thumb_retry_due(
    failed: &mut HashMap<String, std::time::Instant>,
    url: &str,
    now: std::time::Instant,
) -> bool {
    match failed.get(url) {
        None => true,
        Some(at) if now.duration_since(*at) < THUMB_FAILURE_COOLDOWN => false,
        Some(_) => {
            failed.remove(url);
            true
        }
    }
}

/// Kết quả `is_file` có cache theo TTL: trong TTL không chạm đĩa, hết TTL
/// kiểm tra lại và ghi đè.
fn cached_file_exists(
    cache: &mut HashMap<PathBuf, (bool, std::time::Instant)>,
    path: &Path,
    now: std::time::Instant,
    ttl: std::time::Duration,
) -> bool {
    if let Some((exists, at)) = cache.get(path) {
        if now.duration_since(*at) < ttl {
            return *exists;
        }
    }
    let exists = path.is_file();
    cache.insert(path.to_path_buf(), (exists, now));
    exists
}

/// Thu nhỏ thumbnail về bề rộng hiển thị (gấp đôi 120px cho màn DPI cao) trước khi cache:
/// bản đã giải mã trong egui giữ nguyên kích thước ảnh gốc, ảnh 1280px tốn RAM gấp ~28 lần ảnh 240px.
fn downscale_thumb_bytes(bytes: &[u8]) -> Vec<u8> {
    // Đọc kích thước từ header trước: ảnh khai báo quá lớn (bom giải nén) bị
    // loại ngay, không đưa xuống bộ giải mã rồi vào egui decode lần nữa.
    // Trả Vec rỗng làm dấu hiệu loại; nơi gọi không cache gì cả.
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok());
    if let Some((w, h)) = dims {
        if w > 2000 || h > 2000 {
            return Vec::new();
        }
    }
    let mut reader = match image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
    {
        Ok(r) => r,
        Err(_) => return bytes.to_vec(),
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2000);
    limits.max_image_height = Some(2000);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let Ok(img) = reader.decode() else {
        return bytes.to_vec();
    };
    if img.width() <= 240 {
        return bytes.to_vec();
    }
    let small = img.thumbnail(240, 160);
    let mut out = Vec::new();
    match small.write_to(
        &mut std::io::Cursor::new(&mut out),
        image::ImageFormat::Jpeg,
    ) {
        Ok(()) => out,
        Err(_) => bytes.to_vec(),
    }
}

/// Tải + cache một thumbnail. Trả `false` khi tải/giải mã hỏng để nơi gọi đánh dấu không thử lại.
async fn cache_thumbnail(
    client: &reqwest::Client,
    thumbs: &ThumbCache,
    url: String,
    ctx: Option<egui::Context>,
) -> bool {
    const MAX_THUMB_BYTES: usize = 5_000_000;
    if url.is_empty() {
        return false;
    }
    // Đã có trong cache thì không tải lại (fetch lại cùng URL, mục Đã tải đã preload...).
    if thumbs.lock().map(|t| t.contains_key(&url)).unwrap_or(false) {
        return true;
    }
    let Ok(mut resp) = client.get(&url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if bytes.len() + chunk.len() > MAX_THUMB_BYTES {
                    return false;
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return false,
        }
    }
    let bytes = match tokio::task::spawn_blocking(move || downscale_thumb_bytes(&bytes)).await {
        Ok(v) => v,
        Err(_) => return false,
    };
    if bytes.is_empty() {
        return false;
    }
    let evicted = {
        let Ok(mut t) = thumbs.lock() else {
            return false;
        };
        t.insert(url, bytes.into());
        trim_thumb_cache(&mut t, MAX_THUMB_CACHE_ENTRIES, MAX_THUMB_CACHE_BYTES)
    };
    // Dọn cả bản đã giải mã tương ứng, nếu không decode cache của egui phình vô hạn.
    if let Some(ctx) = ctx {
        for key in &evicted {
            ctx.forget_image(&thumb_uri(key));
        }
        // Đánh thức frame để thẻ/row đang hiện placeholder vẽ ảnh vừa về.
        ctx.request_repaint();
    }
    true
}

fn apply_info(
    cards: &Arc<Mutex<Vec<Arc<Card>>>>,
    url: &str,
    mi: &info::MediaInfo,
    refresh_only: bool,
) {
    let Ok(mut cs) = cards.lock() else {
        return;
    };
    let Some(card) = cs.iter_mut().find(|c| c.url == url) else {
        return;
    };
    // Refresh codec về trễ không được đè thẻ đã bắt đầu tải hoặc đã tải xong
    // trong lúc probe còn chạy — kiểm tra ngay dưới khoá, không phải lúc nhặt URL.
    if refresh_only
        && !(matches!(card.state, CardState::Ready) && (card.job.is_none() || card.saved))
    {
        return;
    }
    // Thẻ có thể đang được vẽ ở khung hình trước → copy-on-write.
    let card = Arc::make_mut(card);
    card.title = mi.title.clone();
    card.thumbnail = mi.thumbnail.clone();
    card.duration = mi.duration;
    card.uploader = mi.uploader.clone();
    card.selected = mi.formats.first().map(|f| f.id.clone());
    card.formats = mi.formats.clone();
    card.state = CardState::Ready;
}

fn set_card_error(cards: &Arc<Mutex<Vec<Arc<Card>>>>, url: &str, message: &str) {
    let Ok(mut cs) = cards.lock() else {
        return;
    };
    let Some(card) = cs.iter_mut().find(|c| c.url == url) else {
        return;
    };
    Arc::make_mut(card).state = CardState::InfoError(message.to_string());
}

/// Liệt kê các thẻ đã tải xong mà không xoá thẻ nào, trả về
/// `(mã job, mục đã tải)`.
///
/// `outcome` cho biết trạng thái và file kết quả của một job. Thẻ có job xong
/// nhưng không rõ file nằm đâu, hoặc đã ghi rồi, thì bỏ qua. Người gọi chỉ
/// đánh dấu thẻ sau khi lưu lịch sử thành công (xem `collect_finished`).
fn peek_finished(
    cards: &[Arc<Card>],
    outcome: impl Fn(&str) -> Option<(JobStatus, Option<PathBuf>)>,
    now: u64,
) -> Vec<(String, DownloadedItem)> {
    let mut finished = Vec::new();
    for card in cards {
        let Some(job_id) = card.job.as_ref() else {
            continue;
        };
        if card.saved {
            continue;
        }
        let Some((JobStatus::Done, Some(path))) = outcome(job_id) else {
            continue;
        };
        let mut item = DownloadedItem {
            path,
            title: card.title.clone(),
            url: card.url.clone(),
            thumbnail: card.thumbnail.clone(),
            audio: card.job_mode == FormatMode::Audio,
            size_bytes: 0,
            finished_at: now,
        };
        if item.title.is_empty() {
            item.title = item.file_name();
        }
        finished.push((job_id.clone(), item));
    }
    finished
}

/// Job này còn cần tải lại không.
///
/// `None` = không còn job nào (thẻ chưa tải, hoặc job đã bị xoá) → tải được.
/// Lỗi → thử lại được. Đã huỷ thì để người dùng bấm "Tải lại" (không tự tải
/// lại thứ họ vừa huỷ). Đang chạy hoặc đã xong → không tải lại.
fn status_needs_download(status: Option<JobStatus>) -> bool {
    match status {
        Some(JobStatus::Done) => false,
        Some(JobStatus::Error) => true,
        Some(
            JobStatus::Cancelled | JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging,
        ) => false,
        None => true,
    }
}

/// Các tiền tố tìm kiếm mà yt-dlp hiểu (không phải URL).
const SEARCH_PREFIXES: [&str; 7] = [
    "ytsearch",
    "ytmsearch",
    "scsearch",
    "bbsearch",
    "itunes",
    "book",
    "generic",
];

/// Dòng này là từ khoá tìm kiếm của yt-dlp hay không.
fn is_search_query(line: &str) -> bool {
    SEARCH_PREFIXES.iter().any(|prefix| {
        line.starts_with(prefix)
            && line[prefix.len()..]
                .chars()
                .next()
                .map(|c| c == ':' || c.is_ascii_digit())
                .unwrap_or(false)
    })
}

/// Tách danh sách mục từ nội dung ô nhập, bỏ trùng lặp.
///
/// Mỗi dòng có thể là một URL, nhiều URL ngăn cách bằng dấu phẩy, hoặc một
/// từ khoá tìm kiếm của yt-dlp (`ytsearch5:…`). Trường hợp tìm kiếm giữ
/// nguyên cả phần truy vấn kể cả khoảng trắng.
fn parse_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if is_search_query(line) {
            if seen.insert(line.to_string()) {
                out.push(line.to_string());
            }
            continue;
        }
        for part in line.split_whitespace() {
            // Dấu phẩy cuối token là dấu phân cách ("url1, url2"), không phải
            // một phần của URL — nhưng dấu phẩy trong URL thì giữ nguyên.
            let part = part.trim_end_matches(',');
            let Some(url) = normalize_url(part) else {
                continue;
            };
            if seen.insert(url.clone()) {
                out.push(url);
            }
        }
    }
    out
}

/// Phần văn bản vừa được thêm vào `new` so với `old`, tính theo tiền tố/
/// hậu tố chung dài nhất. Xoá ký tự ở bất cứ đâu cho phần thêm rỗng — khác
/// cách so `starts_with` cũ, vốn biến một lần sửa ở giữa thành "dán toàn bộ".
fn inserted_middle<'a>(old: &str, new: &'a str) -> &'a str {
    let old_b = old.as_bytes();
    let new_b = new.as_bytes();
    let mut prefix = 0;
    while prefix < old_b.len().min(new_b.len())
        && old_b[prefix] == new_b[prefix]
        && new.is_char_boundary(prefix + 1)
        && old.is_char_boundary(prefix + 1)
    {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < (old_b.len() - prefix).min(new_b.len() - prefix)
        && old_b[old_b.len() - 1 - suffix] == new_b[new_b.len() - 1 - suffix]
        && new.is_char_boundary(new_b.len() - suffix - 1)
        && old.is_char_boundary(old_b.len() - suffix - 1)
    {
        suffix += 1;
    }
    &new[prefix..new_b.len() - suffix]
}

/// Chuẩn hoá một mảnh nhập thành URL dùng được, hoặc None nếu không phải URL.
///
/// Chấp nhận mọi scheme có `://` (http, https, rtmp…) và link magnet.
/// Dạng "www.youtube.com/…" thiếu scheme thì thêm `https://` vào.
fn normalize_url(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("magnet:") {
        return Some(t.to_string());
    }
    if let Some((scheme, rest)) = t.split_once("://") {
        let ok_scheme = !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.');
        return (ok_scheme && !rest.is_empty()).then(|| t.to_string());
    }
    if t.starts_with("www.") && t.len() > 4 {
        return Some(format!("https://{t}"));
    }
    None
}

/// Đọc khoảng phạm vi "2-5" (đánh số từ 1) → (start, end) không bao gồm end.
fn parse_range(text: &str, len: usize) -> Option<(usize, usize)> {
    let text = text.trim();
    if text.is_empty() || len == 0 {
        return None;
    }
    let (a, b) = match text.split_once('-') {
        Some((a, b)) => (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?),
        None => {
            let n = text.parse::<usize>().ok()?;
            (n, n)
        }
    };
    if a == 0 || b == 0 {
        return None;
    }
    // Đầu vượt quá danh sách là sai — không được âm thầm lấy thẻ cuối.
    if a > len {
        return None;
    }
    let start = a.min(len);
    let end = b.min(len);
    if start == 0 || start > end {
        return None;
    }
    Some((start - 1, end))
}

/// Định dạng số byte cho người dùng.
fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Định dạng dung lượng gọn (bỏ phần thập phân khi tròn).
fn format_bytes_short(bytes: f64) -> String {
    format_bytes(bytes).replace(".0 ", " ")
}

/// URI dùng cho cả bytes cache lẫn decode cache của egui — phải thống nhất để `forget_image` đúng khoá.
fn thumb_uri(url: &str) -> String {
    format!("bytes://thumb_{}", stable_hash(url))
}

/// Hash ổn định để tạo khoá texture cho ảnh.
fn stable_hash(text: &str) -> u64 {
    let mut hash: u64 = 14695981039346656037;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_theme_due_waits_for_known_focus() {
        // Lúc khởi động egui chưa biết focus (`None`): chưa gửi lệnh và chưa
        // được đánh dấu đã đồng bộ, nếu không sẽ mất lượt gửi khi focus thật đến.
        assert!(!title_bar_theme_due(None, false));
        assert!(!title_bar_theme_due(Some(false), false));
        assert!(title_bar_theme_due(Some(true), false));
        assert!(!title_bar_theme_due(Some(true), true));
    }

    #[test]
    fn parse_urls_splits_on_whitespace_and_comma() {
        let urls = parse_urls("https://a.com/x, https://b.com/y\nhttps://c.com/z");
        assert_eq!(urls.len(), 3);
        assert_eq!(urls[0], "https://a.com/x");
        assert_eq!(urls[1], "https://b.com/y");
        assert_eq!(urls[2], "https://c.com/z");
    }

    #[test]
    fn parse_urls_keeps_commas_inside_url() {
        let urls = parse_urls("https://a.com/watch?ids=1,2,3");
        assert_eq!(urls, vec!["https://a.com/watch?ids=1,2,3".to_string()]);
    }

    #[test]
    fn parse_urls_removes_duplicates_and_ignores_junk() {
        let urls = parse_urls("https://a.com https://a.com không phải url");
        assert_eq!(urls, vec!["https://a.com".to_string()]);
    }

    #[test]
    fn parse_range_reads_one_based_ranges() {
        assert_eq!(parse_range("2-5", 10), Some((1, 5)));
        assert_eq!(parse_range("3", 10), Some((2, 3)));
        assert_eq!(parse_range("0-2", 10), None);
        assert_eq!(parse_range("5-2", 10), None);
        assert_eq!(parse_range("abc", 10), None);
        assert_eq!(parse_range("", 10), None);
        // Vượt quá độ dài danh sách → bị chặn lại.
        assert_eq!(parse_range("8-20", 10), Some((7, 10)));
    }

    #[test]
    fn format_eta_is_human_readable() {
        assert_eq!(format_eta(0), "");
        assert_eq!(format_eta(45), "còn 45s");
        assert_eq!(format_eta(120), "còn 2 phút");
        assert_eq!(format_eta(3660), "còn 1 giờ 1 phút");
    }

    #[test]
    fn format_bytes_short_drops_trailing_zero() {
        assert_eq!(format_bytes_short(45.0 * 1024.0 * 1024.0), "45 MB");
        assert_eq!(format_bytes_short(1.5 * 1024.0 * 1024.0), "1.5 MB");
    }

    #[test]
    fn rate_limit_without_unit_means_megabytes() {
        let n = |s: &str| normalize_rate_limit(Some(s.to_string()));
        assert_eq!(n("2"), Some("2M".to_string()));
        assert_eq!(n(" 1.5 "), Some("1.5M".to_string()));
        // Đã có đơn vị thì giữ nguyên.
        assert_eq!(n("500K"), Some("500K".to_string()));
        assert_eq!(n("2M"), Some("2M".to_string()));
        // Rỗng hoặc không có chữ số thì không đụng tới.
        assert_eq!(n(""), Some(String::new()));
        assert_eq!(n("."), Some(".".to_string()));
        assert_eq!(normalize_rate_limit(None), None);
    }

    #[test]
    fn parse_urls_ignores_empty_input() {
        assert!(parse_urls("").is_empty());
        assert!(parse_urls("   \n ").is_empty());
    }

    #[test]
    fn newer_version_is_detected() {
        // yt-dlp: phiên bản theo ngày.
        assert!(is_newer_version("2025.02.01", "2025.01.15"));
        assert!(!is_newer_version("2025.01.15", "2025.01.15"));
        // Bản nightly đang dùng mới hơn bản stable mới nhất.
        assert!(!is_newer_version("2025.01.15", "2025.01.15.232817"));
        // ffmpeg: chuỗi rút gọn có hậu tố bản dựng.
        assert!(is_newer_version("7.1.2", "7.1.1 (essentials)"));
        assert!(!is_newer_version("7.1.1", "7.1.1 (essentials)"));
        assert!(is_newer_version("8.0", "7.1.1 (essentials)"));
        // Không biết bản đang cài → cho phép cập nhật.
        assert!(is_newer_version("7.1.1", ""));
    }

    #[test]
    fn parse_urls_keeps_search_queries_with_spaces() {
        // Từ khoá tìm kiếm của yt-dlp phải giữ nguyên cả phần truy vấn.
        let urls = parse_urls("ytsearch5:bài hát hay nhất\nhttps://a.com/x");
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0], "ytsearch5:bài hát hay nhất");
        assert_eq!(urls[1], "https://a.com/x");
    }

    #[test]
    fn parse_urls_recognises_other_search_prefixes() {
        assert!(is_search_query("ytsearch:abc"));
        assert!(is_search_query("ytsearch10:abc"));
        assert!(is_search_query("scsearch:abc"));
        assert!(is_search_query("ytmsearch:abc"));
        assert!(!is_search_query("https://a.com/x"));
        assert!(!is_search_query("ytdlp"));
        assert!(!is_search_query("bookworm"));
    }

    #[test]
    fn watch_urls_are_detected_as_single_video() {
        assert!(has_video_id("https://www.youtube.com/watch?v=jNQXAC9IVRw"));
        assert!(has_video_id(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLabc"
        ));
        assert!(has_video_id("https://www.youtube.com/shorts/abcdef"));
        assert!(has_video_id("https://www.youtube.com/live/abcdef"));
        // Kênh / playlist thuần không có mã video.
        assert!(!has_video_id("https://www.youtube.com/@ten/videos"));
        assert!(!has_video_id(
            "https://www.youtube.com/playlist?list=PLabc"
        ));
        assert!(!has_video_id("https://vimeo.com/12345"));
    }

    #[test]
    fn playlist_mode_decides_what_to_expand() {
        let watch = "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLabc";
        let channel = "https://www.youtube.com/@ten/videos";

        // "Tự động": URL có mã video → lấy đúng video đó.
        assert!(wants_single_video(watch, PlaylistMode::Auto));
        // Kênh → bung toàn bộ danh sách.
        assert!(!wants_single_video(channel, PlaylistMode::Auto));
        // "Chỉ video này" → không bao giờ bung.
        assert!(wants_single_video(channel, PlaylistMode::Single));
        // "Luôn bung" → không bao giờ lấy đúng một video.
        assert!(!wants_single_video(watch, PlaylistMode::Full));
    }

    #[test]
    fn quality_chip_ids_differ_between_cards() {
        let scope = egui::Id::unique(("cards", 0u32));
        // Cùng thẻ, khác chip → khác id.
        assert_ne!(quality_chip_id(scope, 1, 0), quality_chip_id(scope, 1, 1));
        // Cùng chip, khác thẻ → khác id (nếu bằng nhau thì các thẻ sẽ tranh
        // nhau một vị trí bấm trong egui).
        assert_ne!(quality_chip_id(scope, 1, 0), quality_chip_id(scope, 2, 0));
    }

    /// Vẽ hai thẻ giống hệt cách app vẽ: mỗi thẻ một phạm vi id riêng, mỗi
    /// thẻ một chip chất lượng.
    fn draw_two_cards(
        ui: &mut egui::Ui,
        first_chip_rect: &mut egui::Rect,
        clicked: &mut [bool; 2],
    ) {
        for (i, uid) in [1u64, 2].into_iter().enumerate() {
            ui.push_id(("card", uid), |ui| {
                ui.vertical(|ui| {
                    let rect =
                        egui::Rect::from_min_size(ui.cursor().min, egui::vec2(90.0, 24.0));
                    if i == 0 {
                        *first_chip_rect = rect;
                    }
                    let resp = ui.interact(
                        rect,
                        quality_chip_id(ui.scope_id(), uid, 0),
                        egui::Sense::click(),
                    );
                    if resp.clicked() {
                        clicked[i] = true;
                    }
                    ui.allocate_space(egui::vec2(90.0, 40.0));
                });
            });
        }
    }

    /// Chip chất lượng của mỗi thẻ phải bấm độc lập.
    ///
    /// egui lưu vị trí bấm theo id, nên hai chip cùng id ở hai thẻ khác nhau sẽ
    /// chồng lên nhau: chip của thẻ sau "chiếm" vị trí của chip thẻ trước và
    /// bấm vào thẻ đầu không ăn — đúng triệu chứng "lúc nhấn được, lúc không".
    #[test]
    fn quality_chip_click_only_hits_its_own_card() {
        let ctx = egui::Context::default();
        let mut first_chip_rect = egui::Rect::NOTHING;
        let mut clicked = [false; 2];

        let input = |events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };

        // Khung 1: vẽ hai thẻ, nhớ vị trí chip của thẻ đầu.
        let mut out = ctx.run_ui(input(Vec::new()), |ui| {
            draw_two_cards(ui, &mut first_chip_rect, &mut clicked)
        });
        out.textures_delta.clear();

        let pos = first_chip_rect.center();
        // Khung 2: nhấn chuột xuống chip của thẻ đầu.
        let mut out = ctx.run_ui(
            input(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ]),
            |ui| draw_two_cards(ui, &mut first_chip_rect, &mut clicked),
        );
        out.textures_delta.clear();

        // Khung 3: thả chuột — lúc này chip nhận sự kiện bấm.
        let mut out = ctx.run_ui(
            input(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }]),
            |ui| draw_two_cards(ui, &mut first_chip_rect, &mut clicked),
        );
        out.textures_delta.clear();

        assert!(clicked[0], "chip của thẻ đầu phải bấm được");
        assert!(!clicked[1], "chip của thẻ sau không được bấm theo");
    }

    /// Vẽ ô nhập link qua đúng helper production `composite_input_box`
    /// (không hint) và ghi lại rect/focus của TextEdit.
    fn draw_url_input(
        ui: &mut egui::Ui,
        text: &mut String,
        rect: &mut egui::Rect,
        focused: &mut bool,
    ) {
        let pal = Palette::light();
        let comp = composite_input_box(ui, text, None, &pal);
        *rect = comp.rect;
        *focused = comp.response.has_focus();
    }

    /// Khung nhập liệu liền khối: dải nút đáy được ngăn bởi đường 1 px, và nút
    /// "Xoá hết" phải mờ khi ô nhập trống, bật lên khi ô nhập có nội dung.
    #[test]
    fn composite_box_footer_separates_and_clear_button_follows_content() {
        let pal = Palette::light();
        // Màu riêng của trạng thái mờ (chỉ dùng ở nút "Xoá hết").
        let dimmed = pal.muted.gamma_multiply(0.55);

        fn render(
            ctx: &egui::Context,
            text: &mut String,
            pal: &Palette,
            width: f32,
        ) -> (Vec<egui::epaint::ClippedShape>, egui::Rect) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.0),
                )),
                ..Default::default()
            };
            let mut rect = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(input, |ui| {
                rect = composite_input_box(ui, text, None, pal).rect;
            });
            out.textures_delta.clear();
            (out.shapes, rect)
        }

        let ctx = egui::Context::default();
        let mut empty = String::new();
        let (shapes, edit_rect) = render(&ctx, &mut empty, &pal, 800.0);
        // Đường ngăn giữa vùng gõ và dải nút: một đoạn ngang trải hết bề rộng
        // hộp, và phải nằm đúng đáy vùng gõ (dải nút không lấn lên chữ).
        let sep_y = shapes.iter().find_map(|s| match &s.shape {
            egui::epaint::Shape::LineSegment { points, .. }
                if (points[1].x - points[0].x).abs() > 400.0 =>
            {
                Some(points[0].y)
            }
            _ => None,
        });
        let sep_y = sep_y.expect("phải có đường ngăn 1 px giữa ô gõ và dải nút đáy");
        assert!(
            (sep_y - edit_rect.max.y).abs() <= 2.0,
            "đường ngăn phải ở đáy vùng gõ: y={sep_y}, đáy vùng gõ={}",
            edit_rect.max.y
        );
        assert!(
            shapes.iter().any(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => t.override_text_color == Some(dimmed),
                _ => false,
            }),
            "ô nhập trống thì nút Xoá hết phải mờ đi"
        );

        let mut filled = String::from("https://example.com/video");
        let (shapes, _) = render(&ctx, &mut filled, &pal, 800.0);
        assert!(
            !shapes.iter().any(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => t.override_text_color == Some(dimmed),
                _ => false,
            }),
            "ô nhập có nội dung thì nút Xoá hết phải bật lên"
        );

        // Cột giữa hẹp (240 px như khi cả hai panel mở ở cửa sổ tối thiểu):
        // nhãn nút phải rút gọn để ba nút không chồng lên nhau.
        let (shapes, _) = render(&ctx, &mut filled, &pal, 240.0);
        let text_of = |pred: &dyn Fn(&str) -> bool| {
            shapes.iter().any(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => pred(t.galley.text()),
                _ => false,
            })
        };
        assert!(
            text_of(&|t| t.contains("File .txt")) && !text_of(&|t| t.contains("Nhập file .txt")),
            "cột hẹp thì nút nhập file phải dùng nhãn rút gọn"
        );
        assert!(
            text_of(&|t| t == "Xoá"),
            "cột hẹp thì nút xoá phải dùng nhãn rút gọn"
        );
    }

    /// Click vào ô nhập phải đặt con trỏ tại điểm click và nhìn thấy được,
    /// kể cả khi egui đã thấy touch screen (khi đó TextEdit dùng Sense::click
    /// và không tự đặt con trỏ theo điểm click) và kể cả khi click lại sau
    /// khi đã mất focus (con trỏ cũ vẫn còn trong state).
    #[test]
    fn url_input_click_shows_cursor_at_click_point() {
        fn frame(
            ctx: &egui::Context,
            events: Vec<egui::Event>,
            text: &mut String,
            rect: &mut egui::Rect,
            focused: &mut bool,
        ) -> Vec<egui::epaint::ClippedShape> {
            let input = egui::RawInput {
                time: Some(ctx.input(|i| i.time) + 0.05),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| draw_url_input(ui, text, rect, focused));
            out.textures_delta.clear();
            out.shapes
        }
        // scenario: 0 click thường, 1 đã có touch, 2 cuộn chuột xuống
        // rồi click, 3 click đáy khung, 4 ô trống, 5 mất focus rồi click lại.
        let run = |scenario: u32| {
            let ctx = egui::Context::default();
            let mut text = if scenario == 4 {
                String::new()
            } else {
                "https://example.com/video\n".repeat(30)
            };
            let mut rect = egui::Rect::NOTHING;
            let mut focused = false;
            if scenario == 1 || scenario == 5 {
                frame(
                    &ctx,
                    vec![egui::Event::Touch {
                        device_id: egui::TouchDeviceId(1),
                        id: egui::TouchId(1),
                        phase: egui::TouchPhase::Start,
                        pos: egui::pos2(100.0, 20.0),
                        force: None,
                    }],
                    &mut text,
                    &mut rect,
                    &mut focused,
                );
                frame(
                    &ctx,
                    vec![egui::Event::Touch {
                        device_id: egui::TouchDeviceId(1),
                        id: egui::TouchId(1),
                        phase: egui::TouchPhase::End,
                        pos: egui::pos2(100.0, 20.0),
                        force: None,
                    }],
                    &mut text,
                    &mut rect,
                    &mut focused,
                );
            } else {
                frame(&ctx, Vec::new(), &mut text, &mut rect, &mut focused);
            }
            let origin = rect.min;
            if scenario == 2 {
                // Cuộn xuống trong ô rồi click vào dòng đầu đang thấy.
                frame(
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(origin + egui::vec2(10.0, 10.0)),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, -180.0),
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Wheel,
                            modifiers: egui::Modifiers::default(),
                        },
                    ],
                    &mut text,
                    &mut rect,
                    &mut focused,
                );
                for _ in 0..3 {
                    frame(&ctx, Vec::new(), &mut text, &mut rect, &mut focused);
                }
            }
            let pos = if scenario == 3 {
                origin + egui::vec2(10.0, 110.0)
            } else if scenario == 5 {
                origin + egui::vec2(10.0, 60.0)
            } else {
                origin + egui::vec2(10.0, 10.0)
            };
            if scenario == 5 {
                // Click dòng đầu (đặt con trỏ), click ra ngoài khung (mất
                // focus), rồi mới click `pos` ở dưới: click này phải tự đặt
                // lại con trỏ dù con trỏ cũ vẫn còn trong state.
                let pos_a = origin + egui::vec2(10.0, 10.0);
                for p in [pos_a, egui::pos2(10.0, 400.0)] {
                    frame(
                        &ctx,
                        vec![
                            egui::Event::PointerMoved(p),
                            egui::Event::PointerButton {
                                pos: p,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: egui::Modifiers::default(),
                            },
                        ],
                        &mut text,
                        &mut rect,
                        &mut focused,
                    );
                    frame(
                        &ctx,
                        vec![egui::Event::PointerButton {
                            pos: p,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: egui::Modifiers::default(),
                        }],
                        &mut text,
                        &mut rect,
                        &mut focused,
                    );
                }
                frame(&ctx, Vec::new(), &mut text, &mut rect, &mut focused);
                assert!(
                    ctx.input(|i| i.has_touch_screen()),
                    "scenario 5: phải đang ở touch mode (Sense::click khi chưa focus)"
                );
                assert!(
                    ctx.memory(|m| m.focused()).is_none(),
                    "scenario 5: click ra ngoài phải làm ô nhập mất focus"
                );
            }
            frame(
                &ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
                &mut text,
                &mut rect,
                &mut focused,
            );
            frame(
                &ctx,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                }],
                &mut text,
                &mut rect,
                &mut focused,
            );
            let shapes = frame(&ctx, Vec::new(), &mut text, &mut rect, &mut focused);
            (focused, shapes, rect, pos)
        };
        // Con trỏ được vẽ thành một đoạn thẳng đứng tại vị trí con trỏ.
        // Đoạn đó phải nằm ngay tại điểm click: x cách điểm click vài px
        // (con trỏ đậu ở ranh giới ký tự gần nhất), y trong hàng chứa điểm
        // click, và giao với clip rect của nó (click sát đáy khung thì
        // con trỏ có thể bị cắt một phần).
        fn cursor_near_click(shapes: &[egui::epaint::ClippedShape], pos: egui::Pos2) -> bool {
            shapes.iter().any(|s| {
                let egui::epaint::Shape::LineSegment { points, .. } = &s.shape else {
                    return false;
                };
                if points.len() != 2 || points[0].x != points[1].x || points[0].y == points[1].y {
                    return false;
                }
                let (y0, y1) = (
                    points[0].y.min(points[1].y),
                    points[0].y.max(points[1].y),
                );
                let visible = s.clip_rect.contains(points[0])
                    || s.clip_rect.contains(points[1])
                    || s.clip_rect.contains(egui::pos2(points[0].x, (y0 + y1) / 2.0));
                visible
                    && (points[0].x - pos.x).abs() <= 16.0
                    && pos.y >= y0 - 8.0
                    && pos.y <= y1 + 8.0
            })
        }
        for scenario in 0..6 {
            let (focused, shapes, _rect, pos) = run(scenario);
            assert!(focused, "scenario {scenario}: click phải cho ô nhập nhận focus");
            assert!(
                cursor_near_click(&shapes, pos),
                "scenario {scenario}: con trỏ phải hiện ngay tại điểm click {pos:?}"
            );
        }
    }

    #[test]
    fn parse_range_rejects_start_past_the_end() {
        // Đầu vượt quá danh sách → báo sai, không âm thầm lấy thẻ cuối.
        assert_eq!(parse_range("20-30", 5), None);
        assert_eq!(parse_range("6", 5), None);
        // Đuôi vượt thì vẫn lấy tới cuối.
        assert_eq!(parse_range("3-30", 5), Some((2, 5)));
    }

    #[test]
    fn parse_urls_keeps_magnet_and_other_schemes() {
        let magnet = "magnet:?xt=urn:btih:abc123";
        assert_eq!(parse_urls(magnet), vec![magnet.to_string()]);
        assert_eq!(
            parse_urls("rtmp://a.com/live"),
            vec!["rtmp://a.com/live".to_string()]
        );
        // Thiếu scheme → thêm https://.
        assert_eq!(
            parse_urls("www.a.com/x"),
            vec!["https://www.a.com/x".to_string()]
        );
        assert!(parse_urls("không phải url").is_empty());
    }

    #[test]
    fn apply_info_fills_the_card_and_ignores_unknown_url() {
        let cards = Arc::new(Mutex::new(vec![Arc::new(Card::new(
            "https://a.com/x".to_string(),
        ))]));
        let mi = info::MediaInfo {
            title: "Tiêu đề".into(),
            thumbnail: "https://img".into(),
            duration: Some(10.0),
            uploader: "Kênh".into(),
            formats: vec![info::FormatOption {
                id: "137".into(),
                label: "1080p".into(),
                height: 1080,
                fps: Some(30.0),
                size_bytes: Some(123),
            }],
            size_bytes: None,
        };
        apply_info(&cards, "https://khong-co.com/y", &mi, false);
        assert_eq!(cards.lock().unwrap().len(), 1);
        apply_info(&cards, "https://a.com/x", &mi, false);
        let cs = cards.lock().unwrap();
        let card = &cs[0];
        assert_eq!(card.title, "Tiêu đề");
        assert_eq!(card.selected.as_deref(), Some("137"));
        assert_eq!(card.formats.len(), 1);
        assert!(matches!(card.state, CardState::Ready));
    }

    #[test]
    fn refresh_apply_info_skips_busy_card() {
        let mut c = Card::new("https://a.com/x".to_string());
        c.state = CardState::Ready;
        c.job = Some("job1".to_string());
        c.title = "cũ".into();
        c.selected = Some("999".to_string());
        let cards = Arc::new(Mutex::new(vec![Arc::new(c)]));
        let mi = info::MediaInfo {
            title: "mới".into(),
            thumbnail: String::new(),
            duration: None,
            uploader: String::new(),
            formats: vec![info::FormatOption {
                id: "137".into(),
                label: "1080p".into(),
                height: 1080,
                fps: None,
                size_bytes: None,
            }],
            size_bytes: None,
        };
        // Refresh codec về trễ: thẻ đang tải phải giữ nguyên lựa chọn cũ.
        apply_info(&cards, "https://a.com/x", &mi, true);
        {
            let cs = cards.lock().unwrap();
            assert_eq!(cs[0].title, "cũ");
            assert_eq!(cs[0].selected.as_deref(), Some("999"));
        }
        // Áp thông tin thường (fetch ban đầu) vẫn ghi đè.
        apply_info(&cards, "https://a.com/x", &mi, false);
        let cs = cards.lock().unwrap();
        assert_eq!(cs[0].title, "mới");
        assert_eq!(cs[0].selected.as_deref(), Some("137"));
    }

    #[test]
    fn only_finished_cards_move_to_history() {
        let card = |url: &str, id: Option<&str>| {
            let mut c = Card::new(url.to_string());
            c.job = id.map(str::to_string);
            c.job_mode = FormatMode::Audio;
            Arc::new(c)
        };
        let outcome = |id: &str| match id {
            "done" => Some((JobStatus::Done, Some(PathBuf::from("out/bai.mp3")))),
            "busy" => Some((JobStatus::Downloading, None)),
            "nopath" => Some((JobStatus::Done, None)),
            _ => None,
        };
        let cards = vec![
            card("u1", Some("done")),
            card("u2", Some("busy")),
            card("u3", Some("nopath")),
            card("u4", None),
        ];
        // Peek không xoá thẻ: collect_finished chỉ xoá sau khi lưu lịch sử xong.
        let finished = peek_finished(&cards, outcome, 42);
        assert_eq!(cards.len(), 4);
        assert_eq!(finished.len(), 1);
        let (id, item) = &finished[0];
        assert_eq!(id, "done");
        assert_eq!(item.title, "bai.mp3");
        assert!(item.audio);
        assert_eq!(item.finished_at, 42);
    }

    #[test]
    fn saved_card_is_not_recorded_twice() {
        let mut card = Card::new("u1".to_string());
        card.job = Some("done".to_string());
        card.saved = true;
        let outcome = |_: &str| Some((JobStatus::Done, Some(PathBuf::from("out/bai.mp4"))));
        assert!(peek_finished(&[Arc::new(card)], outcome, 42).is_empty());
    }

    #[test]
    fn batch_label_follows_the_selected_mode() {
        assert_eq!(
            batch_download_label(FormatMode::Video, AudioFormat::Mp3, 5),
            "⬇  Tải 5 video đã chọn"
        );
        assert_eq!(
            batch_download_label(FormatMode::Audio, AudioFormat::Mp3, 5),
            "⬇  Tải âm thanh MP3 (5 mục đã chọn)"
        );
    }

    #[test]
    fn playlist_is_offered_only_for_video_links_with_a_list_in_auto_mode() {
        let url = "https://www.youtube.com/watch?v=abc&list=PLx";
        assert!(should_offer_playlist(url, PlaylistMode::Auto));
        assert!(!should_offer_playlist(url, PlaylistMode::Single));
        assert!(!should_offer_playlist(url, PlaylistMode::Full));
        for other in [
            "https://www.youtube.com/watch?v=abc",
            "https://www.youtube.com/watch?v=abc&list=",
            "https://www.youtube.com/playlist?list=PLx",
        ] {
            assert!(!should_offer_playlist(other, PlaylistMode::Auto), "{other}");
        }
    }

    #[test]
    fn set_card_error_marks_the_card() {
        let cards = Arc::new(Mutex::new(vec![Arc::new(Card::new(
            "https://a.com/x".to_string(),
        ))]));
        set_card_error(&cards, "https://a.com/x", "hỏng rồi");
        let cs = cards.lock().unwrap();
        assert!(matches!(&cs[0].state, CardState::InfoError(m) if m == "hỏng rồi"));
    }

    #[test]
    fn probe_targets_split_at_cap() {
        let all = vec!["a".to_string(), "b".into(), "c".into()];
        let (probe, skipped) = split_probe_targets(all.clone(), 2);
        assert_eq!(probe, ["a", "b"]);
        assert_eq!(skipped, ["c"]);
        let (probe, skipped) = split_probe_targets(all.clone(), 10);
        assert_eq!(probe.len(), 3);
        assert!(skipped.is_empty());
        let (probe, skipped) = split_probe_targets(all, 0);
        assert!(probe.is_empty());
        assert_eq!(skipped.len(), 3);
    }

    #[test]
    fn thumb_cache_trim_evicts_down_to_cap() {
        let mut cache = ThumbCacheInner::default();
        for i in 0..5 {
            cache.insert(format!("u{i}"), Arc::from(vec![1u8].into_boxed_slice()));
        }
        trim_thumb_cache(&mut cache, 2, usize::MAX);
        assert_eq!(cache.len(), 2);
        trim_thumb_cache(&mut cache, 10, usize::MAX);
        assert_eq!(cache.len(), 2);
        // Trần theo byte: thêm ảnh 10 byte, trần 15 byte → tổng không vượt 15.
        for i in 0..3 {
            cache.insert(
                format!("big{i}"),
                Arc::from(vec![1u8; 10].into_boxed_slice()),
            );
        }
        trim_thumb_cache(&mut cache, 10, 15);
        assert!(cache.map.values().map(|b| b.len()).sum::<usize>() <= 15);
    }

    #[test]
    fn downscale_rejects_oversized_dimensions() {
        use std::io::Cursor;
        // Ảnh đen đặc 2001x2000 nén PNG còn rất nhỏ nhưng giải mã tốn ~12 MB;
        // lớn hơn nữa (10000x10000) là bom RAM. Phải bị loại trước khi vào cache/egui decode.
        let img = image::DynamicImage::new_rgb8(2001, 2000);
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(downscale_thumb_bytes(&png).is_empty());
    }

    #[test]
    fn downscale_thumb_shrinks_wide_image_to_display_width() {
        use std::io::Cursor;
        let img = image::DynamicImage::new_rgb8(800, 400);
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let small = downscale_thumb_bytes(&png);
        let decoded = image::load_from_memory(&small).unwrap();
        assert_eq!(decoded.width(), 240);
        assert!(small.len() < png.len());
    }

    #[test]
    fn custom_tool_path_blocks_managed_install() {
        let custom = Some("C:/my/yt-dlp.exe".to_string());
        let blank = Some("   ".to_string());
        // Đường dẫn riêng đã điền → không được cài bản app quản lý đè lên.
        assert!(has_custom_tool_path(Tool::Ytdlp, &custom, &None));
        assert!(has_custom_tool_path(Tool::Ffmpeg, &None, &custom));
        // Trống / toàn khoảng trắng → coi như không đặt đường dẫn riêng.
        assert!(!has_custom_tool_path(Tool::Ytdlp, &None, &None));
        assert!(!has_custom_tool_path(Tool::Ytdlp, &blank, &None));
        // JS runtime không có đường dẫn riêng trong cài đặt.
        assert!(!has_custom_tool_path(Tool::Js, &custom, &custom));
    }

    #[test]
    fn failed_card_can_be_retried_but_finished_one_cannot() {
        assert!(status_needs_download(None));
        assert!(status_needs_download(Some(JobStatus::Error)));
        // Đã huỷ thì không tự tải lại (người dùng bấm "Tải lại").
        assert!(!status_needs_download(Some(JobStatus::Cancelled)));
        // Đang chạy hoặc đã xong → không tải lại.
        assert!(!status_needs_download(Some(JobStatus::Queued)));
        assert!(!status_needs_download(Some(JobStatus::Downloading)));
        assert!(!status_needs_download(Some(JobStatus::Merging)));
        assert!(!status_needs_download(Some(JobStatus::Done)));
    }

    #[test]
    fn inserted_middle_only_returns_added_text() {
        // Thêm vào cuối (dán link mới xuống dòng dưới).
        assert_eq!(
            inserted_middle("https://a.com/1", "https://a.com/1\nhttps://b.com/2"),
            "\nhttps://b.com/2"
        );
        // Xoá ký tự đầu / xoá ở giữa / xoá dòng đầu: không có phần thêm.
        assert_eq!(inserted_middle("https://a.com/1", "ttps://a.com/1"), "");
        assert_eq!(inserted_middle("https://a.com/xyz", "https://a.com/xz"), "");
        assert_eq!(
            inserted_middle("https://a.com/1\nhttps://b.com/2", "https://b.com/2"),
            ""
        );
        // Gõ thêm một ký tự ở giữa: phần thêm chỉ là ký tự đó.
        assert_eq!(inserted_middle("https://a.com/x", "https://a.com/xy"), "y");
        // Dán URL thay vùng chọn ở giữa: phần thêm là chính URL đã dán.
        assert_eq!(
            inserted_middle("abc XYZ def", "abc https://b.com/2 def"),
            "https://b.com/2"
        );
        // Chữ đa byte: dán URL sau chữ tiếng Việt vẫn nhận ra URL.
        assert!(inserted_middle("tiếng ", "tiếng https://b.com/2").contains("://"));
        // Xoá ký tự thường sau chữ đa byte: không panic, không thành URL.
        assert!(inserted_middle("aếx", "aế").len() < 8);
    }

    #[tokio::test]
    async fn concurrency_cancel_aborts_stuck_tasks() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flip = Arc::clone(&cancel);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            flip.store(true, Ordering::Relaxed);
        });
        let started = std::time::Instant::now();
        let out = run_with_concurrency(vec!["x".to_string()], 1, &cancel, |_| async move {
            std::future::pending::<()>().await;
            "x".to_string()
        })
        .await;
        assert!(out.is_empty());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "huỷ phải cắt task treo ngay, không chờ nó xong"
        );
    }

    #[test]
    fn thumb_cache_evicts_least_recently_used() {
        let mut cache = ThumbCacheInner::default();
        for i in 0..5 {
            cache.insert(format!("u{i}"), Arc::from(vec![1u8].into_boxed_slice()));
        }
        // Ảnh đang hiện được chạm tới → không bị đá ra đầu tiên.
        assert!(cache.get_touch("u0").is_some());
        trim_thumb_cache(&mut cache, 2, usize::MAX);
        assert_eq!(cache.len(), 2);
        assert!(cache.contains_key("u0"));
        assert!(cache.contains_key("u4"));
        assert!(!cache.contains_key("u1"));
    }

    #[test]
    fn thumb_failure_retry_due_after_cooldown() {
        let mut failed: HashMap<String, std::time::Instant> = HashMap::new();
        let now = std::time::Instant::now();
        // Chưa từng lỗi → được thử.
        assert!(thumb_retry_due(&mut failed, "u", now));
        failed.insert("u".to_string(), now);
        // Mới lỗi → chưa thử lại.
        assert!(!thumb_retry_due(&mut failed, "u", now));
        // Hết thời gian chờ → được thử lại và được gỡ khỏi danh sách lỗi.
        let later = now + std::time::Duration::from_secs(61);
        assert!(thumb_retry_due(&mut failed, "u", later));
        assert!(!failed.contains_key("u"));
    }

    #[test]
    fn cached_file_exists_respects_ttl() {
        use std::time::{Duration, Instant};
        let path = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-exists-{}-{}.txt",
            std::process::id(),
            stable_hash("cached_file_exists_respects_ttl")
        ));
        std::fs::write(&path, b"x").unwrap();
        let mut cache: HashMap<PathBuf, (bool, Instant)> = HashMap::new();
        let now = Instant::now();
        let ttl = Duration::from_secs(10);
        assert!(cached_file_exists(&mut cache, &path, now, ttl));
        std::fs::remove_file(&path).unwrap();
        // Trong TTL: dùng kết quả cũ, không chạm đĩa.
        assert!(cached_file_exists(&mut cache, &path, now, ttl));
        // Hết TTL: kiểm tra lại và cập nhật.
        assert!(!cached_file_exists(
            &mut cache,
            &path,
            now + Duration::from_secs(11),
            ttl
        ));
        let _ = std::fs::remove_file(&path);
    }
}