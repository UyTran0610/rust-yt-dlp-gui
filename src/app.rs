//! Giao diện người dùng (egui): nhập URL, xem thẻ video, tải về, quản lý file
//! đã tải, cài đặt công cụ.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use egui::{Color32, Rect, RichText, Stroke, Vec2, pos2};
use tokio::task::JoinSet;

use crate::download::{FormatMode, JobManager, JobStatus, ToolConfig};
use crate::history::{self, DownloadedItem, History};
use crate::tools::{
    can_install_ffmpeg, custom_tool_path_missing, ffmpeg_ready, finish_ytdlp_install,
    has_custom_tool_path, infer_ytdlp_channel, install_with_progress, is_newer_version,
    run_ffmpeg_install, sync_manager_tools, tool_parts, try_begin_install, ytdlp_needs_install,
    Tool, ToolState, ToolStatus, UpdateCheck,
};
use crate::urls::{
    added_has_url, batch_download_label, decode_import_text, inserted_middle, parse_range,
    parse_urls, should_offer_playlist, wants_single_video,
};
use crate::settings::{
    AudioFormat, CookieSource, JsRuntimeChoice, Mp3Quality, PlaylistMode, Settings,
    SponsorBlockMode, ThemeMode, UiScale, UpdateChannel, VideoCodec,
};
use crate::{clipboard, ffmpeg, info, jsruntime, paths, window, ytdlp};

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

/// Kết quả hộp thoại file chạy ở luồng nền (`spawn_blocking`), UI tiêu thụ
/// ở khung hình sau trên luồng chính — dialog blocking không được nằm
/// trong `ui` nếu không treo mọi tiến trình tải cùng cửa sổ.
#[derive(Default)]
struct DialogSlots {
    output_dir: Option<PathBuf>,
    output_busy: bool,
    /// (định danh ô nhập, đường dẫn) — tránh ô này ăn kết quả của ô khác.
    path_pick: Option<(String, PathBuf)>,
    path_busy: bool,
    import: Option<Result<Vec<String>, String>>,
    import_busy: bool,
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

/// Ảnh chụp nhẹ của một job cho mỗi frame: không clone `Settings` như `Job` đầy đủ.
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

/// Ảnh chụp thẻ + job dùng chung trong một khung hình (`logic` → `ui`).
type FrameSnapshot = (Vec<Arc<Card>>, HashMap<String, JobView>);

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
    /// (uid thẻ, URL, tiêu đề, format) — gắn job theo uid như mọi thao tác
    /// khác, không theo URL có thể trùng giữa các thẻ.
    start: Option<(u64, String, String, Option<String>)>,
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
    /// Cần dò lại công cụ: đặt khi một đợt dò chạm đúng lúc đang cài một
    /// công cụ và phải dừng — `logic` chạy lại khi mọi công cụ hết Working.
    pending_tool_resolve: Arc<AtomicBool>,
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
    /// Các đường dẫn đang có đợt kiểm tra đĩa ở nền (chặn spawn trùng mỗi frame).
    history_exists_inflight: Arc<Mutex<HashSet<PathBuf>>>,
    /// Tăng mỗi lần history thay đổi; khoá của bộ lọc tìm kiếm đã tính.
    history_generation: u64,
    history_filter_cache: Option<(String, u64, Vec<usize>)>,
    /// Mốc phát hiện job Done đầu tiên trong đợt — chờ ngắn để gộp nhiều lượt
    /// hoàn tất gần nhau thành một lần ghi `history.json`.
    finished_pending_since: Option<std::time::Instant>,
    /// Lượt ghi `history.json` đang chạy ở blocking pool (đọc/ghi toàn file
    /// kèm `sync_all` sẽ khựng luồng UI trên đĩa chậm): kết quả về qua kênh,
    /// `logic` tiêu thụ ở khung sau. `force` chờ lấy kết quả trước khi ghi
    /// đồng bộ để hai lượt ghi không đè nhau.
    history_save_rx: Option<std::sync::mpsc::Receiver<Result<History, String>>>,
    /// (job ids, thông báo thành công) của lượt ghi đang bay.
    history_save_pending: Option<(HashSet<String>, String)>,
    /// Các lượt tải đã bấm nhưng phải chờ có ffmpeg: url → chế độ lúc bấm.
    /// Có ffmpeg là tự tải tiếp, người dùng không phải bấm lại.
    /// HashMap để kiểm tra mỗi thẻ là O(1), không quét tuyến tính mỗi frame.
    waiting_ffmpeg: HashMap<String, FormatMode>,
    /// Ảnh chụp thẻ+job của khung hiện tại: `logic` chụp một lần, `ui` dùng lại
    /// thay vì khoá và quét cards/jobs lần nữa trong cùng khung.
    frame_snapshot: Option<FrameSnapshot>,
    /// Hộp thoại file nền: kết quả chờ `logic`/`path_field` tiêu thụ.
    dialogs: Arc<Mutex<DialogSlots>>,
}

/// Đọc lại file → thêm các mục → ghi (dùng cho cả đường đồng bộ lẫn blocking
/// pool). Trả bản đã lưu để nơi gọi thay bản trong RAM.
fn write_history_items(path: &Path, items: Vec<DownloadedItem>) -> Result<History, String> {
    let mut stored = History::default();
    stored
        .update(path, |history| {
            for item in items {
                history.add(item);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(stored)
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
        // Không clear_tmp_dir() ở đây: chạy sau clear_dead_sessions chậm sẽ xoá
        // trúng thư mục tmp của lượt tải vừa bắt đầu ngay sau khi mở app.
        rt.spawn_blocking(paths::clear_dead_sessions);
        // File dự phòng yt-dlp.exe.<pid>.old sót của lần cập nhật trước:
        // tiến trình giữ nó đã chết nên giờ xoá được.
        rt.spawn_blocking(ytdlp::cleanup_stale_backups);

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
        let (settings, settings_readonly) = match Settings::load_with_notice() {
            Ok((s, Some(message))) => {
                // File hỏng đã giữ .bak / vài trường lùi mặc định: phải báo
                // thay vì âm thầm mở với cài đặt trắng.
                notice.set(message, true);
                (s, false)
            }
            Ok((s, None)) => (s, false),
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

        // ffmpeg quản lý/đường dẫn riêng ghi ngay vào cấu hình: tải bấm trước
        // khi `ffmpeg -version` ở nền xong vẫn được truyền --ffmpeg-location.
        // Không quét PATH ở luồng UI: PATH có ổ mạng chết làm `is_file` treo
        // tới timeout của OS trước khi cửa sổ đầu tiên hiện — nhánh PATH do
        // `resolve_tools` ở nền lo (xem `spawn_blocking` tại đó).
        let seeded_ffmpeg = Settings::tool_path(&settings.ffmpeg_path)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(ffmpeg::find_existing);
        let manager = Arc::new(JobManager::new(
            rt.clone(),
            ToolConfig {
                ytdlp: ytdlp::find_existing().unwrap_or_else(ytdlp::managed_path),
                ffmpeg: seeded_ffmpeg.clone(),
                ytdlp_version: None,
                output_dir: output_dir.clone(),
            },
        ));

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            // Client này chỉ tải thumbnail: tự đi từng bước chuyển hướng để
            // kiểm tra đích (chặn URL ngoài trỏ vào mạng riêng/local).
            .redirect(reqwest::redirect::Policy::none())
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
            pending_tool_resolve: Arc::new(AtomicBool::new(false)),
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
            history_exists_inflight: Arc::new(Mutex::new(HashSet::new())),
            history_generation: 0,
            history_filter_cache: None,
            finished_pending_since: None,
            history_save_rx: None,
            history_save_pending: None,
            waiting_ffmpeg: HashMap::new(),
            frame_snapshot: None,
            dialogs: Arc::default(),
        };
        if let Ok(mut t) = app.tools.lock() {
            t.ffmpeg_path = seeded_ffmpeg;
        }
        app.apply_theme(cc.egui_ctx.clone());
        app.effective_theme = cc.egui_ctx.theme();
        cc.egui_ctx
            .set_zoom_factor(app.settings.ui_scale.zoom_factor());
        app.apply_download_options();
        app.resolve_tools();
        window::setup(cc);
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
        // Đặt ngay, trước khi egui gửi `SetTheme` ở cuối khung hình này.
        window::set_title_bar_dark(ctx.theme() == egui::Theme::Dark);
        ctx.style_mut_of(egui::Theme::Light, |s| {
            apply_style(s, &Palette::light());
        });
        ctx.style_mut_of(egui::Theme::Dark, |s| {
            apply_style(s, &Palette::dark());
        });
        let reduce = self.settings.reduce_motion;
        ctx.all_styles_mut(|s| apply_motion(s, reduce));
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
        self.manager.set_options(self.settings.clone());
    }

    /// Tuỳ chọn dò thông tin — dùng chung cookie/proxy/JS runtime với lúc tải
    /// để "Lấy thông tin" không đi thẳng khi đã đặt proxy.
    fn fetch_options(&self) -> info::FetchOptions {
        info::FetchOptions {
            cookie_source: self.settings.cookie_source,
            cookies_file: Settings::trimmed(&self.settings.cookies_file),
            vcodec_prefix: self.settings.video_codec.vcodec_prefix().map(str::to_string),
            single: false,
            proxy: Settings::trimmed(&self.settings.proxy),
            js_runtime_choice: self.settings.js_runtime,
            ytdlp_version: self.tools.lock().ok().and_then(|t| t.ytdlp_version.clone()),
            playlist_limit: Some(MAX_INFO_PROBES),
        }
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
        // Mốc chỉ được ghi sau khi hỏi GitHub thành công (xem nhánh yt-dlp):
        // ghi trước như trước đây khiến một lần mất mạng làm im lặng cả ngày.
        let now = history::now_secs();
        let check_due = now.saturating_sub(self.settings.last_update_check_at) >= 86_400;
        // --- ffmpeg: tuỳ chọn trong settings.json → bản app quản lý → PATH → tải mới ---
        {
            let auto_install = can_install_ffmpeg(&self.settings.ffmpeg_path);
            let tools = Arc::clone(&self.tools);
            let pending_resolve = Arc::clone(&self.pending_tool_resolve);
            let manager = Arc::clone(&self.manager);
            let custom = Settings::tool_path(&self.settings.ffmpeg_path);
            let gen = {
                let mut g = 0;
                if let Ok(mut t) = self.tools.lock() {
                    t.ffmpeg_gen += 1;
                    g = t.ffmpeg_gen;
                }
                g
            };
            self.rt.spawn(async move {
                // Đường dẫn riêng: không tự chạy thử lúc mở app (settings.json
                // bị chép từ nơi lạ không được thành mã chạy ngay) — chờ người
                // dùng bấm "Kiểm tra đường dẫn" trong Cài đặt (`probe_custom_tool`).
                let has_custom = custom.is_some();
                let ffmpeg = if has_custom {
                    custom.map(PathBuf::from).filter(|p| p.is_file())
                } else {
                    // Như nhánh JS runtime: quét PATH có thể treo trên ổ mạng
                    // chết — chạy ở blocking pool, không chặn worker async.
                    tokio::task::spawn_blocking(|| {
                        ffmpeg::find_existing()
                            .or_else(|| paths::find_in_path(ffmpeg::binary_name()))
                    })
                    .await
                    .ok()
                    .flatten()
                };
                let (version, version_err) = if has_custom {
                    (None, None)
                } else {
                    match ffmpeg.as_ref() {
                        Some(p) => match ffmpeg::version(p).await {
                            Ok(v) => (Some(v), None),
                            Err(e) => (None, Some(e.to_string())),
                        },
                        None => (None, None),
                    }
                };
                let missing = ffmpeg.is_none();
                if let Ok(mut t) = tools.lock() {
                    // Probe cũ về trễ hơn lần dò mới: bỏ qua, lần mới đã ghi.
                    if t.ffmpeg_gen != gen {
                        return;
                    }
                    // Đang cài dở (dò lại do đổi cài đặt): không đè trạng thái,
                    // nếu không sẽ có hai đợt cài cùng ghi một file. Đánh dấu
                    // để `logic` dò lại khi cài xong, kẻo lựa chọn mới bị
                    // trạng thái của đợt cài cũ ghi đè mất.
                    if matches!(t.ffmpeg_status, ToolStatus::Working(_, _)) {
                        pending_resolve.store(true, Ordering::Relaxed);
                        return;
                    }
                    // Đường dẫn riêng chưa kiểm tra: Missing (panel hiện nút
                    // Kiểm tra) thay vì Ready giả như đã dò phiên bản xong.
                    t.ffmpeg_status = if ffmpeg.is_some() && !has_custom {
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
        let pending_resolve = Arc::clone(&self.pending_tool_resolve);
        let manager = Arc::clone(&self.manager);
        let custom_ytdlp = Settings::tool_path(&self.settings.ytdlp_path);
        let channel = self.settings.update_channel;
        let installed_channel = self.settings.installed_ytdlp_channel;
        let gen = {
            let mut g = 0;
            if let Ok(mut t) = self.tools.lock() {
                t.ytdlp_gen += 1;
                g = t.ytdlp_gen;
            }
            g
        };
        self.rt.spawn(async move {
            let has_custom = custom_ytdlp.is_some();
            // Đường dẫn riêng: không tự chạy thử lúc mở app (xem nhánh ffmpeg).
            let resolved = if has_custom {
                custom_ytdlp.map(PathBuf::from).filter(|p| p.is_file())
            } else {
                // Blocking pool như nhánh ffmpeg: xem chú thích tại đó.
                tokio::task::spawn_blocking(|| {
                    ytdlp::find_existing()
                        .or_else(|| paths::find_in_path(ytdlp::binary_name()))
                })
                .await
                .ok()
                .flatten()
            };
            match resolved {
                Some(path) => {
                    let (version, version_err) = if has_custom {
                        (None, None)
                    } else {
                        match ytdlp::version(&path).await {
                            Ok(v) => (Some(v), None),
                            Err(e) => (None, Some(e.to_string())),
                        }
                    };
                    let is_managed = path == ytdlp::managed_path();
                    // Probe cũ về trễ hơn lần dò mới: bỏ qua toàn bộ đợt này.
                    if tools.lock().map(|t| t.ytdlp_gen != gen).unwrap_or(false) {
                        return;
                    }
                    let version_err_saved = version_err.clone();
                    // Kênh bản quản lý đang cài: suy từ tag vừa đọc (nightly
                    // 4 phần) là chuẩn nhất, thiếu mới dùng giá trị đã lưu.
                    let effective_channel = version
                        .as_deref()
                        .and_then(infer_ytdlp_channel)
                        .or(installed_channel);
                    if let Ok(mut t) = tools.lock() {
                        // Đang cài dở (đổi kênh cập nhật giữa chừng): không đè
                        // Working thành Ready, nếu không đợt cài thứ hai sẽ
                        // ghi cùng file `.new` và hỏng file. Đánh dấu để dò
                        // lại khi cài xong (xem nhánh ffmpeg).
                        if matches!(t.ytdlp_status, ToolStatus::Working(_, _)) {
                            pending_resolve.store(true, Ordering::Relaxed);
                            return;
                        }
                        t.ytdlp_path = Some(path);
                        t.ytdlp_version = version.clone();
                        if is_managed && !has_custom {
                            t.ytdlp_channel = effective_channel;
                        }
                        // Chưa kiểm tra đường dẫn riêng: Missing + nút Kiểm tra
                        // ở panel thay vì Ready như đã biết phiên bản.
                        t.ytdlp_status = if has_custom {
                            ToolStatus::Missing
                        } else {
                            match version_err {
                                Some(e) => ToolStatus::Failed(e),
                                None => ToolStatus::Ready,
                            }
                        };
                    }
                    sync_manager_tools(&tools, &manager);
                    // Tự kiểm tra và cài bản mới mỗi lần mở app — chỉ cho bản app quản lý,
                    // không ghi đè đường dẫn tuỳ chỉnh hay bản trên PATH của người dùng.
                    if !has_custom && is_managed && check_due {
                      if let Ok(latest) = ytdlp::latest_version(channel).await {
                        // Kênh/đường dẫn đổi trong lúc chờ: đợt mới đã xử lý,
                        // không cài bản của kênh cũ đè lên tools\yt-dlp.exe.
                        if tools.lock().map(|t| t.ytdlp_gen != gen).unwrap_or(false) {
                            return;
                        }
                        // Hỏi GitHub thành công mới ghi mốc kiểm tra (UI lưu
                        // vào settings ở `logic`): lỗi mạng không được chặn
                        // đợt kiểm tra ngày mai.
                        if let Ok(mut t) = tools.lock() {
                            t.ytdlp_last_check_at = now;
                        }
                        if ytdlp_needs_install(
                            &latest,
                            version.as_deref().unwrap_or(""),
                            effective_channel,
                            channel,
                        ) {
                          if try_begin_install(&tools, Tool::Ytdlp) {
                            match install_with_progress(&tools, Tool::Ytdlp, channel).await {
                                Ok(version) => {
                                    finish_ytdlp_install(&tools, Ok(version), channel)
                                }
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
                    // Đã đặt đường dẫn riêng mà file không có: không tự tải
                    // bản quản lý vào tools\ (sẽ không bao giờ được dùng).
                    if has_custom {
                        if let Ok(mut t) = tools.lock() {
                            if t.ytdlp_gen == gen {
                                t.ytdlp_status = ToolStatus::Missing;
                                t.ytdlp_path = None;
                            }
                        }
                    } else if try_begin_install(&tools, Tool::Ytdlp) {
                        let result = install_with_progress(&tools, Tool::Ytdlp, channel).await;
                        finish_ytdlp_install(&tools, result, channel);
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
        // Dò PATH có thể chạm ổ mạng đã chết và treo luồng UI vài giây — chạy
        // ở blocking pool, xong mới cập nhật trạng thái và đọc phiên bản.
        let choice = self.settings.js_runtime;
        let pending_resolve = Arc::clone(&self.pending_tool_resolve);
        let tools = Arc::clone(&self.tools);
        let rt = Arc::clone(&self.rt);
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            let found = rt
                .spawn_blocking(move || jsruntime::resolve(choice))
                .await
                .unwrap_or(None);
            {
                let Ok(mut t) = tools.lock() else { return };
                // Đang cài Deno: không đè Working thành Unknown. Đánh dấu
                // để dò lại khi cài xong (xem `resolve_tools`).
                if matches!(t.js_status, ToolStatus::Working(_, _)) {
                    pending_resolve.store(true, Ordering::Relaxed);
                    return;
                }
                t.js_path = found.as_ref().map(|r| r.path.clone());
                t.js_kind = found.as_ref().map(|r| r.kind);
                if found.is_none() {
                    t.js_version = None;
                }
                t.js_status = match choice {
                    // Người dùng chủ động tắt → không coi là lỗi.
                    JsRuntimeChoice::None => ToolStatus::Ready,
                    // Có file chưa đủ: chờ probe phiên bản ở nền xác nhận chạy được.
                    _ if found.is_some() => ToolStatus::Unknown,
                    _ => ToolStatus::Missing,
                };
            }
            ctx.request_repaint();
            // Đọc phiên bản ở nền. Chỉ ghi khi đường dẫn vẫn là runtime vừa
            // dò (tránh probe cũ đè lựa chọn mới hơn).
            if let Some(runtime) = found {
                let path = runtime.path.clone();
                match jsruntime::version(&path).await {
                    Ok(version) => {
                        if let Ok(mut t) = tools.lock() {
                            if t.js_path.as_deref() == Some(path.as_path())
                                && !matches!(t.js_status, ToolStatus::Working(_, _))
                            {
                                t.js_version = Some(version);
                                t.js_status = ToolStatus::Ready;
                            }
                        }
                    }
                    Err(e) => {
                        if let Ok(mut t) = tools.lock() {
                            if t.js_path.as_deref() == Some(path.as_path())
                                && !matches!(t.js_status, ToolStatus::Working(_, _))
                            {
                                t.js_status = ToolStatus::Failed(e.to_string());
                            }
                        }
                    }
                }
                ctx.request_repaint();
            }
        });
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
            finish_ytdlp_install(&tools, result, channel);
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

    /// Chạy thử đường dẫn công cụ riêng khi người dùng bấm "Kiểm tra đường
    /// dẫn" — lúc mở app đường dẫn này không tự chạy (xem `resolve_tools`).
    fn probe_custom_tool(&self, tool: Tool) {
        let (raw, gen) = {
            let Ok(mut t) = self.tools.lock() else {
                return;
            };
            match tool {
                Tool::Ytdlp => {
                    t.ytdlp_gen += 1;
                    (self.settings.ytdlp_path.clone(), t.ytdlp_gen)
                }
                Tool::Ffmpeg => {
                    t.ffmpeg_gen += 1;
                    (self.settings.ffmpeg_path.clone(), t.ffmpeg_gen)
                }
                Tool::Js => return,
            }
        };
        let Some(custom) = Settings::tool_path(&raw) else {
            return;
        };
        let path = PathBuf::from(custom);
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            let result = match tool {
                Tool::Ytdlp => ytdlp::version(&path).await,
                Tool::Ffmpeg => ffmpeg::version(&path).await,
                Tool::Js => return,
            };
            {
                let Ok(mut t) = tools.lock() else {
                    return;
                };
                let parts = tool_parts(&mut t, tool);
                if *parts.gen != gen || matches!(&*parts.status, ToolStatus::Working(_, _)) {
                    return;
                }
                *parts.path = Some(path);
                match result {
                    Ok(v) => {
                        *parts.version = Some(v);
                        *parts.status = ToolStatus::Ready;
                    }
                    Err(e) => {
                        *parts.version = None;
                        *parts.status = ToolStatus::Failed(e.to_string());
                    }
                }
            }
            sync_manager_tools(&tools, &manager);
            ctx.request_repaint();
        });
    }

    /// Hỏi phiên bản mới nhất rồi so với bản đang cài. Chỉ khi có bản mới thì
    /// panel Cài đặt mới hiện nút cập nhật.
    fn check_update(&self, tool: Tool) {
        let tools = Arc::clone(&self.tools);
        let channel = self.settings.update_channel;
        let installed_channel = self.settings.installed_ytdlp_channel;
        if let Ok(mut t) = tools.lock() {
            *tool_parts(&mut t, tool).update = UpdateCheck::Checking;
        }
        self.rt.spawn(async move {
            let latest = tool.latest_version(channel).await;
            if let Ok(mut t) = tools.lock() {
                let current = tool_parts(&mut t, tool).version.clone();
                let result = match latest {
                    Ok(latest) => {
                        // yt-dlp: khác kênh đã cài cũng tính là có bản mới,
                        // kể cả khi số stable nhỏ hơn số nightly.
                        let needs = if tool == Tool::Ytdlp {
                            ytdlp_needs_install(
                                &latest,
                                current.as_deref().unwrap_or(""),
                                installed_channel.or(t.ytdlp_channel),
                                channel,
                            )
                        } else {
                            is_newer_version(&latest, current.as_deref().unwrap_or(""))
                        };
                        if tool == Tool::Ytdlp {
                            t.ytdlp_last_check_at = history::now_secs();
                        }
                        if needs {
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
        if self.history_save_rx.is_some() {
            if force {
                // Xoá thẻ/thoát app: chờ lượt ghi nền xong rồi mới tiếp tục
                // ghi đồng bộ phần còn lại — hai lượt ghi song song sẽ đè
                // mất bản ghi của nhau (xem `write_history_items`).
                self.finish_history_save_blocking();
            } else {
                self.poll_history_save();
                return;
            }
        }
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
            let index: HashMap<&str, usize> = jobs
                .iter()
                .enumerate()
                .map(|(i, j)| (j.id.as_str(), i))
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
        let mut job_ids: HashSet<String> = HashSet::with_capacity(finished.len());
        for (job_id, mut item) in finished {
            item.size_bytes = std::fs::metadata(&item.path).map(|m| m.len()).unwrap_or(0);
            job_ids.insert(job_id);
            items.push(item);
        }
        let message = match items.as_slice() {
            [item] => format!("Đã tải xong \"{}\". Đã thêm vào mục Đã tải", item.title),
            _ => format!("Đã tải xong {} file. Đã thêm vào mục Đã tải", items.len()),
        };
        self.history_save_pending = Some((job_ids, message));
        if force {
            let result = write_history_items(&self.history_path, items);
            self.apply_history_save(result);
        } else {
            // Ghi ở blocking pool: `logic` chỉ tiêu thụ kết quả ở khung sau.
            let (tx, rx) = std::sync::mpsc::channel();
            self.history_save_rx = Some(rx);
            self.finished_pending_since = None;
            let path = self.history_path.clone();
            let ctx = self.egui_ctx.clone();
            self.rt.spawn(async move {
                let result =
                    tokio::task::spawn_blocking(move || write_history_items(&path, items))
                        .await
                        .unwrap_or_else(|_| Err("Không lưu được danh sách đã tải".to_string()));
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        }
    }

    /// Tiêu thụ kết quả lượt ghi history nền nếu đã xong (không chặn).
    fn poll_history_save(&mut self) {
        let outcome = match &self.history_save_rx {
            Some(rx) => match rx.try_recv() {
                Ok(result) => Some(Some(result)),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(None),
            },
            None => None,
        };
        match outcome {
            Some(Some(result)) => {
                self.history_save_rx = None;
                self.apply_history_save(result);
            }
            Some(None) => {
                self.history_save_rx = None;
                self.history_save_pending = None;
                self.last_finished_failure = Some(std::time::Instant::now());
            }
            None => {}
        }
    }

    /// Chờ lượt ghi history nền xong (đường `force`: xoá thẻ/thoát app).
    fn finish_history_save_blocking(&mut self) {
        let result = self.history_save_rx.take().and_then(|rx| rx.recv().ok());
        match result {
            Some(result) => self.apply_history_save(result),
            None => {
                self.history_save_pending = None;
                self.last_finished_failure = Some(std::time::Instant::now());
            }
        }
    }

    /// Áp kết quả lượt ghi history: cập nhật bản trong RAM, đánh dấu thẻ,
    /// thông báo. Dùng chung cho đường đồng bộ (`force`) và đường nền.
    fn apply_history_save(&mut self, result: Result<History, String>) {
        let Some((job_ids, message)) = self.history_save_pending.take() else {
            return;
        };
        match result {
            Ok(stored) => {
                self.history = stored;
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
        self.drop_thumbnails(&[url.to_string()]);
    }

    /// Gỡ nhiều thumbnail một lần: dựng `HashSet` ảnh lịch sử còn dùng một
    /// lần cho cả đợt thay vì quét toàn bộ lịch sử cho từng thẻ bị xoá.
    fn drop_thumbnails(&self, urls: &[String]) {
        if urls.is_empty() {
            return;
        }
        let in_history: HashSet<&str> = self
            .history
            .items
            .iter()
            .map(|i| i.thumbnail.as_str())
            .collect();
        let mut seen: HashSet<&str> = HashSet::new();
        for url in urls {
            if url.is_empty() || in_history.contains(url.as_str()) || !seen.insert(url.as_str()) {
                continue;
            }
            if let Ok(mut thumbs) = self.thumbs.lock() {
                thumbs.remove(url);
            }
            self.egui_ctx.forget_image(&thumb_uri(url));
        }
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
        let now = std::time::Instant::now();
        let cached = self
            .history_exists
            .lock()
            .ok()
            .and_then(|cache| cached_file_exists(&cache, path, now, HISTORY_EXISTS_TTL));
        if let Some(exists) = cached {
            return exists;
        }
        // Hết TTL/chưa có: kiểm tra đĩa ở nền (ổ ngoài/ổ mạng có thể treo vài
        // giây), frame này vẽ giá trị cũ — hoặc mặc định "còn file".
        let should_spawn = self
            .history_exists_inflight
            .lock()
            .map(|mut set| set.insert(path.to_path_buf()))
            .unwrap_or(false);
        if should_spawn {
            let cache = Arc::clone(&self.history_exists);
            let inflight = Arc::clone(&self.history_exists_inflight);
            let ctx = self.egui_ctx.clone();
            let owned = path.to_path_buf();
            self.rt.spawn_blocking(move || {
                let exists = owned.is_file();
                if let Ok(mut cache) = cache.lock() {
                    cache.insert(owned.clone(), (exists, std::time::Instant::now()));
                }
                if let Ok(mut set) = inflight.lock() {
                    set.remove(&owned);
                }
                ctx.request_repaint();
            });
        }
        self.history_exists
            .lock()
            .ok()
            .and_then(|cache| cache.get(path).map(|(exists, _)| *exists))
            .unwrap_or(true)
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

    /// Đưa kênh yt-dlp đã cài và mốc kiểm tra thành công từ ToolState
    /// (task nền ghi) vào settings trên luồng UI — nơi duy nhất giữ Settings.
    fn sync_tool_state_to_settings(&mut self) {
        let snapshot = self
            .tools
            .lock()
            .ok()
            .map(|t| (t.ytdlp_channel, t.ytdlp_last_check_at));
        let Some((channel, checked_at)) = snapshot else {
            return;
        };
        let mut changed = false;
        if let Some(channel) = channel {
            if self.settings.installed_ytdlp_channel != Some(channel) {
                self.settings.installed_ytdlp_channel = Some(channel);
                changed = true;
            }
        }
        if checked_at > 0 && checked_at != self.settings.last_update_check_at {
            self.settings.last_update_check_at = checked_at;
            changed = true;
        }
        if changed {
            self.save_settings();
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

    /// Chọn nơi lưu bản sao của một file đã tải. Hộp thoại lẫn việc copy
    /// đều ở luồng nền: dialog blocking trong `ui` sẽ đóng băng cửa sổ.
    fn save_copy(&self, src: PathBuf, name: &str) {
        let dir = src
            .parent()
            .unwrap_or(&self.output_dir)
            .to_path_buf();
        let name = name.to_string();
        let notice = self.notice.clone();
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            let dest = tokio::task::spawn_blocking(move || {
                rfd::FileDialog::new()
                    .set_file_name(&name)
                    .set_directory(&dir)
                    .save_file()
            })
            .await
            .ok()
            .flatten();
            let Some(dest) = dest else {
                ctx.request_repaint();
                return;
            };
            let src2 = src.clone();
            let dest2 = dest.clone();
            let copied =
                tokio::task::spawn_blocking(move || crate::download::copy_to(&src2, &dest2)).await;
            match copied {
                Ok(Ok(())) => notice.set(format!("Đã lưu: {}", dest.display()), false),
                Ok(Err(e)) => notice.set(e.to_string(), true),
                Err(_) => notice.set("Không lưu được file", true),
            }
            ctx.request_repaint();
        });
    }

    // ------------------------------------------------------------------
    // Tải thông tin video
    // ------------------------------------------------------------------

    fn fetch_all(&mut self) {
        let urls = parse_urls(&self.url_input);
        self.fetch_urls(urls);
    }

    /// Nhập danh sách URL từ file `.txt` (mỗi dòng một URL). Dialog và
    /// việc đọc file (tối đa 2 MB) chạy nền; kết quả chờ `apply_dialog_results`.
    fn import_urls_from_file(&self) {
        {
            let Ok(mut dialogs) = self.dialogs.lock() else {
                return;
            };
            if dialogs.import_busy {
                return;
            }
            dialogs.import_busy = true;
        }
        let dialogs = Arc::clone(&self.dialogs);
        let rt = Arc::clone(&self.rt);
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            let path = rt
                .spawn_blocking(|| {
                    rfd::FileDialog::new()
                        .add_filter("Danh sách URL", &["txt"])
                        .pick_file()
                })
                .await
                .ok()
                .flatten();
            let result = match path {
                Some(path) => Some(
                    rt.spawn_blocking(move || {
                        if std::fs::metadata(&path)
                            .map(|m| m.len())
                            .unwrap_or(0)
                            > MAX_IMPORT_FILE_BYTES
                        {
                            return Err("File danh sách quá lớn (tối đa 2 MB)".to_string());
                        }
                        let bytes = std::fs::read(&path).map_err(|_| {
                            "Không đọc được file danh sách URL".to_string()
                        })?;
                        Ok(parse_urls(&decode_import_text(&bytes)))
                    })
                    .await
                    .unwrap_or_else(|_| Err("Không đọc được file danh sách URL".to_string())),
                ),
                None => None,
            };
            if let Ok(mut slot) = dialogs.lock() {
                slot.import_busy = false;
                if let Some(result) = result {
                    slot.import = Some(result);
                }
            }
            ctx.request_repaint();
        });
    }

    /// Gộp URL nhập từ file vào ô nhập (gọi trên luồng UI).
    fn merge_imported_urls(&mut self, incoming: Vec<String>) {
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

    /// Tiêu thụ kết quả hộp thoại nền đã về: thư mục lưu mới và URL nhập.
    fn apply_dialog_results(&mut self) {
        let (output_dir, import) = match self.dialogs.lock() {
            Ok(mut dialogs) => (dialogs.output_dir.take(), dialogs.import.take()),
            Err(_) => return,
        };
        if let Some(dir) = output_dir {
            self.output_dir = dir;
            self.settings.set_output_dir(self.output_dir.clone());
            self.save_settings();
            self.manager.set_output_dir(self.output_dir.clone());
        }
        match import {
            Some(Ok(urls)) => self.merge_imported_urls(urls),
            Some(Err(message)) => self.notice.set(message, true),
            None => {}
        }
    }

    /// Dọn sau khi thẻ đã bị gỡ khỏi danh sách: thumbnail, chiều cao đã đo,
    /// job đã kết thúc. Một chỗ duy nhất để trường mới của thẻ không bị sót
    /// ở một trong các nơi xoá thẻ. Không dùng cho thẻ đang tải bị xoá lẻ
    /// (`remove_card`): ở đó phải huỷ rồi chờ tiến trình dừng mới quên job.
    fn purge_cards(&mut self, removed: Vec<Arc<Card>>) {
        let thumbs: Vec<String> = removed
            .iter()
            .filter(|c| !c.thumbnail.is_empty())
            .map(|c| c.thumbnail.clone())
            .collect();
        self.drop_thumbnails(&thumbs);
        for card in &removed {
            self.card_heights.remove(&card.uid);
            if let Some(id) = &card.job {
                self.manager.forget(id);
            }
        }
    }

    /// Xoá các thẻ không còn phiên tải đang chạy (giữ lại thẻ đang tải).
    fn clear_idle_cards(&mut self) {
        // Ghi lịch sử các job vừa xong trước khi quên job cùng thẻ bị xoá.
        self.collect_finished(true);
        self.fetch_cancel.store(true, Ordering::Relaxed);
        let removed: Vec<Arc<Card>> = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let manager = &self.manager;
            let ids: Vec<String> = cards.iter().filter_map(|c| c.job.clone()).collect();
            let statuses = manager.statuses(&ids);
            let mut kept: Vec<Arc<Card>> = Vec::new();
            let mut removed: Vec<Arc<Card>> = Vec::new();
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
                    removed.push(card);
                }
            }
            *cards = kept;
            removed
        };
        self.purge_cards(removed);
        self.prune_waiting();
    }

    /// Bỏ các lượt chờ ffmpeg mà thẻ không còn nữa.
    fn prune_waiting(&mut self) {
        if let Ok(cards) = self.cards.lock() {
            let urls: HashSet<&str> = cards.iter().map(|c| c.url.as_str()).collect();
            self.waiting_ffmpeg.retain(|url, _| urls.contains(url.as_str()));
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
        self.purge_cards(removed);
    }

    /// Xoá mọi thẻ có URL này (kể cả thẻ chưa `saved`) rồi quên job của
    /// chúng — dùng cho retry/redownload, nơi `fetch_urls` sẽ từ chối URL
    /// nếu còn thẻ cũ sót lại.
    fn remove_cards_with_url(&mut self, url: &str) {
        self.collect_finished(true);
        let removed: Vec<Arc<Card>> = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let (removed, kept) = cards.drain(..).partition(|c| c.url == url);
            *cards = kept;
            removed
        };
        self.purge_cards(removed);
    }

    /// Xoá một thẻ theo `uid`; nếu đang tải thì huỷ phiên tải trước.
    /// Ghi lịch sử job vừa xong trước: quên job là mất cơ hội ghi bản ghi.
    fn remove_card(&mut self, uid: u64) {
        self.collect_finished(true);
        let (removed, fetch_orphaned) = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            let Some(pos) = cards.iter().position(|c| c.uid == uid) else {
                return;
            };
            let removed = cards.remove(pos);
            let orphaned = removed_last_loading_card(&removed, &cards);
            (removed, orphaned)
        };
        // Không còn thẻ nào chờ thông tin: dừng đợt lấy, nếu không nút "Đang
        // lấy…" và dòng "Đang lấy thông tin…" còn treo tới khi yt-dlp chạy xong.
        if fetch_orphaned {
            self.fetch_cancel.store(true, Ordering::Relaxed);
        }
        self.card_heights.remove(&removed.uid);
        self.drop_thumbnail(&removed.thumbnail);
        if let Some(id) = removed.job.clone() {
            match self.manager.find(&id).map(|j| j.status) {
                Some(JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging) => {
                    self.manager.cancel_background(&id);
                    // Thẻ đã đi: chờ tiến trình dừng hẳn rồi quên job, nếu
                    // không job (và options của nó) nằm trong manager cả phiên.
                    self.manager.forget_when_finished(id);
                }
                Some(_) => self.manager.forget(&id),
                None => {}
            }
        }
        self.prune_waiting();
    }

    /// yt-dlp đang trỏ đường dẫn riêng nhưng chưa chạy thử lần nào trong
    /// phiên này — không dùng cho tới khi người dùng bấm “Kiểm tra đường dẫn”.
    fn ytdlp_custom_unprobed(&self) -> bool {
        let has_custom =
            has_custom_tool_path(Tool::Ytdlp, &self.settings.ytdlp_path, &None);
        if !has_custom {
            return false;
        }
        let version = self
            .tools
            .lock()
            .ok()
            .and_then(|t| t.ytdlp_version.clone());
        custom_tool_unprobed(true, version.as_deref())
    }

    /// Đợt lấy thông tin mới có bắt đầu được ngay không — kiểm tra trước khi
    /// xoá thẻ cũ để retry/redownload không làm mất thẻ khi `fetch_urls` từ chối.
    fn can_fetch(&self) -> bool {
        !self.fetching.load(Ordering::Relaxed)
            && !self.ytdlp_custom_unprobed()
            && self
                .tools
                .lock()
                .map(|t| t.ytdlp_path.is_some())
                .unwrap_or(false)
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
        // Ghi history các lượt vừa xong trước khi fetch_urls có thể purge
        // thẻ để nhường chỗ: quên job là mất bản ghi "Đã tải".
        self.collect_finished(true);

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

        if self.ytdlp_custom_unprobed() {
            self.notice.set(
                "Đường dẫn yt-dlp riêng chưa được kiểm tra. Mở Cài đặt và bấm \"Kiểm tra đường dẫn\" trước",
                true,
            );
            return;
        }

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
        let mut skipped_urls = pending.len().saturating_sub(MAX_PENDING_URLS);
        pending.truncate(MAX_PENDING_URLS);

        // Tạo thẻ ngay để người dùng thấy trạng thái "Đang lấy thông tin…".
        let playlist_mode = self.settings.playlist_mode;
        let dropped_saved: Vec<Arc<Card>>;
        {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            // Vượt trần tổng thẻ: dọn thẻ đã tải xong cũ nhất (lịch sử đã giữ
            // bản ghi), rồi thẻ không còn phiên tải đang chạy. Thẻ đang tải
            // được giữ; phần đợt mới vượt trần thì cắt và tính vào bỏ qua.
            let ids: Vec<String> = cards.iter().filter_map(|c| c.job.clone()).collect();
            let statuses = self.manager.statuses(&ids);
            dropped_saved =
                drop_to_card_cap(&mut cards, pending.len(), MAX_TOTAL_CARDS, &statuses);
            let excess = (cards.len() + pending.len()).saturating_sub(MAX_TOTAL_CARDS);
            let cut = excess.min(pending.len());
            pending.truncate(pending.len() - cut);
            skipped_urls += cut;
            for url in &pending {
                let mut card = Card::new(url.clone());
                card.offer_playlist = should_offer_playlist(url, playlist_mode);
                cards.push(Arc::new(card));
            }
        }
        self.purge_cards(dropped_saved);
        if pending.is_empty() {
            // Mọi thẻ hiện có đều đang chạy và đã chạm trần: không tạo thêm.
            self.notice.set(
                "Danh sách đã đầy và các thẻ đang tải vẫn chưa xong. Đợi tải xong rồi lấy tiếp",
                false,
            );
            return;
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
        if self.ytdlp_custom_unprobed() {
            self.notice.set(
                "Đường dẫn yt-dlp riêng chưa được kiểm tra. Mở Cài đặt và bấm \"Kiểm tra đường dẫn\" trước",
                true,
            );
            return;
        }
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
        self.purge_cards(vec![old]);
        self.waiting_ffmpeg.remove(url);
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
        let fetch_opts = self.fetch_options();

        rt.spawn(async move {
            // 1. Dò từng URL: là video đơn hay playlist/kênh/album.
            //    Không đoán bằng "list=" nên kênh YouTube, album SoundCloud và
            //    trang cá nhân cũng được nhận diện đúng.
            // Ngân sách entry dùng chung cả đợt: playlist nào về cũng bị cắt
            // ngay trong `resolve_targets`, không giữ hàng nghìn entry chờ splice.
            let entry_budget = Arc::new(AtomicUsize::new(MAX_INFO_PROBES));
            let resolved = resolve_targets(&ytdlp, &pending, fetch_opts.clone(), playlist_mode, &fetch_cancel, &entry_budget).await;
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
                    truncated_count += splice_playlist_entries(
                        &mut cs,
                        &mut existing,
                        url,
                        &list.entries,
                        &mut budget,
                    );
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
                        apply_info(&cards, url, mi, false, None);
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
                            apply_info(&cards, &url, &mi, false, None);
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
                Ok(cs) => {
                    let loading: HashSet<&str> = cs
                        .iter()
                        .filter(|c| matches!(c.state, CardState::Loading))
                        .map(|c| c.url.as_str())
                        .collect();
                    expected
                        .iter()
                        .filter(|url| loading.contains(url.as_str()))
                        .cloned()
                        .collect()
                }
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

    /// Chưa dò xong phiên bản (kể cả dò lỗi) → chưa chắc chắn có ffmpeg:
    /// xếp vào `waiting_ffmpeg` thay vì tải thiếu --ffmpeg-location.
    fn ffmpeg_available(&self) -> bool {
        self.tools
            .lock()
            .map(|t| ffmpeg_ready(&t))
            .unwrap_or(false)
    }

    /// Bắt đầu tải cho đúng thẻ `uid` (task nền có thể đã splice danh sách
    /// giữa lúc vẽ — URL có thể trùng, uid thì không).
    fn start_download_for_card(
        &mut self,
        uid: u64,
        url: &str,
        title: &str,
        format_id: Option<String>,
    ) {
        self.start_download_as(Some(uid), url, title, format_id, self.mode);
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
                    .map(|c| (c.uid, c.title.clone(), c.selected.clone()))
            });
            if let Some((uid, title, format_id)) = card {
                self.start_download_as(Some(uid), &url, &title, format_id, mode);
            }
        }
    }

    fn start_download_as(
        &mut self,
        card_uid: Option<u64>,
        url: &str,
        title: &str,
        format_id: Option<String>,
        mode: FormatMode,
    ) {
        // Thẻ đích đã biến mất (task nền splice): không tạo job mồ côi.
        if let Some(uid) = card_uid {
            let exists = self
                .cards
                .lock()
                .map(|cs| cs.iter().any(|c| c.uid == uid))
                .unwrap_or(false);
            if !exists {
                return;
            }
        }
        if self.ytdlp_custom_unprobed() {
            self.notice.set(
                "Đường dẫn yt-dlp riêng chưa được kiểm tra. Mở Cài đặt và bấm \"Kiểm tra đường dẫn\" trước",
                true,
            );
            return;
        }
        // Thiếu ffmpeg: để tải xong mới lỗi thì file tạm bị xoá, tốn băng
        // thông. Xếp hàng chờ, banner phía trên mời cài ngay.
        if self.needs_ffmpeg(mode) && !self.ffmpeg_available() {
            self.waiting_ffmpeg.insert(url.to_string(), mode);
            return;
        }
        self.waiting_ffmpeg.remove(url);
        let job_id = self
            .manager
            .start(url.to_string(), title.to_string(), mode, format_id);
        let old_job = if let Ok(mut cards) = self.cards.lock() {
            cards
                .iter_mut()
                .find(|c| match card_uid {
                    Some(uid) => c.uid == uid,
                    None => c.url == url,
                })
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
        let ready: Vec<(u64, String, String, Option<String>)> = {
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
                .map(|c| (c.uid, c.url.clone(), c.title.clone(), c.selected.clone()))
                .collect()
        };
        for (uid, url, title, format_id) in ready {
            self.start_download_for_card(uid, &url, &title, format_id);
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
        let mut opts = self.fetch_options();
        opts.single = true;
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
            Arc::clone(&self.manager),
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
    #[allow(clippy::too_many_arguments)]
    fn spawn_codec_refresh(
        rt: Arc<tokio::runtime::Runtime>,
        cards: Arc<Mutex<Vec<Arc<Card>>>>,
        manager: Arc<JobManager>,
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
            let candidates: Vec<(String, Option<String>, bool)> = cards
                .iter()
                .filter(|c| c.state == CardState::Ready)
                .map(|c| (c.url.clone(), c.job.clone(), c.saved))
                .collect();
            let ids: Vec<String> = candidates
                .iter()
                .filter_map(|(_, job, _)| job.clone())
                .collect();
            let statuses = manager.statuses(&ids);
            candidates
                .into_iter()
                .filter(|(_, job, saved)| {
                    refresh_allowed(
                        job.as_deref(),
                        *saved,
                        job.as_ref().and_then(|id| statuses.get(id).copied()),
                    )
                })
                .map(|(url, _, _)| url)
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
                let manager = Arc::clone(&manager);
                let opts = opts.clone();
                async move {
                    // Lỗi: giữ thẻ cũ nguyên trạng. Đánh dấu lỗi ở đây sẽ
                    // xoá thông tin tốt sẵn có chỉ vì refresh trượt.
                    match info::fetch(&ytdlp, &url, &opts).await {
                        Ok(mi) => {
                            apply_info(&cards, &url, &mi, true, Some(&manager));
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

                    // Khối hai dòng: đo trước kích thước để egui canh giữa được cả khối.
                    let title = RichText::new("Tải video & audio")
                        .size(18.0)
                        .bold_font()
                        .color(pal.fg);
                    let subtitle = RichText::new("Hỗ trợ 1000+ nguồn")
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
            // Chỉ coi là "dán" khi phần thêm vào chứa mục `parse_urls` chấp
            // nhận (kể cả www./magnet/ytsearch) — tránh bắt khi gõ tay từng ký tự.
            if added_has_url(added) {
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

        // Đang lấy đợt khác: giữ `pending_fetch` để `logic` chạy lại khi
        // đợt xong, thay vì gọi `fetch_all` (sẽ bị từ chối) rồi mất trigger.
        if fetch_clicked
            || pending_fetch_due(
                self.pending_fetch,
                self.fetching.load(Ordering::Relaxed),
            )
        {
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
            .map(|t| (ffmpeg_ready(&t), t.ffmpeg_status.clone()))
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
                ui.ctx().copy_text(content);
                ui.close();
            }
            if ui.button("Cắt").clicked() {
                let selected = clipboard::selected_text(&self.url_input, &edit_state_id, ui.ctx());
                if !selected.is_empty() {
                    ui.ctx().copy_text(selected);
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
        let waiting_urls: HashSet<&str> =
            self.waiting_ffmpeg.keys().map(|u| u.as_str()).collect();
        let ready_count = cards
            .iter()
            .filter(|c| {
                c.state == CardState::Ready
                    && c.chosen
                    && !waiting_urls.contains(c.url.as_str())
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
                    // Chỉ bỏ thẻ lỗi khi đợt lấy mới chắc chắn chạy được:
                    // fetch_urls từ chối lúc đang lấy thì thẻ phải còn nguyên.
                    if self.can_fetch() {
                        self.remove_cards_with_url(&url);
                        self.fetch_urls(vec![url]);
                    } else {
                        self.notice.set(
                            "Đang lấy thông tin. Đợi đợt này xong rồi thử lại",
                            false,
                        );
                    }
                }
                if let Some(uid) = actions.toggle_chosen {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.uid == uid) {
                            let card = Arc::make_mut(card);
                            card.chosen = !card.chosen;
                        }
                    }
                }
                if let Some((uid, url, title, format_id)) = actions.start {
                    self.start_download_for_card(uid, &url, &title, format_id);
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
                    self.waiting_ffmpeg.remove(&url);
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
                    self.manager.cancel_background(&job_id);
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
        if self.waiting_ffmpeg.contains_key(&card.url) {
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
                    card.uid,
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
                            // File phụ (vd phụ đề) chuyển lỗi: vẫn Done vì
                            // video chính đã xong, nhưng phải báo để biết mà tải lại.
                            if let Some(err) = &job.error {
                                ui.label(
                                    RichText::new(err.clone())
                                        .color(pal.error)
                                        .size(SIZE_SECONDARY),
                                );
                            }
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
                            card.uid,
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
                                card.uid,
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
                // Chỉ thay thẻ cũ khi đợt lấy mới chắc chắn chạy được.
                // Xoá mọi thẻ cùng URL, không chỉ thẻ đã saved: thẻ đã
                // "Tải bản khác" (saved=false) sót lại làm fetch_urls từ chối.
                if self.can_fetch() {
                    self.remove_cards_with_url(&url);
                    self.fetch_urls(vec![url]);
                } else {
                    self.notice.set(
                        "Đang lấy thông tin. Đợi đợt này xong rồi thử lại",
                        false,
                    );
                }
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
        let custom_missing = custom_tool_path_missing(
            tool,
            &self.settings.ytdlp_path,
            &self.settings.ffmpeg_path,
            path.as_deref(),
        );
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
        let mut probe_custom = false;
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
                        RichText::new(if custom_missing {
                            "Không tìm thấy file ở đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để app tự tải"
                        } else {
                            "Đang dùng đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để app tự tải"
                        })
                        .color(pal.muted)
                        .size(SIZE_SECONDARY),
                    );
                    if ui
                        .add(secondary_button("Kiểm tra đường dẫn", pal))
                        .clicked()
                    {
                        probe_custom = true;
                    }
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
                    RichText::new(if custom_missing {
                        "Không tìm thấy file ở đường dẫn riêng; đang dùng bản tự tìm"
                    } else {
                        "Đang dùng đường dẫn riêng. Hãy tự cập nhật file đó"
                    })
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
        if probe_custom {
            self.probe_custom_tool(tool);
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
                    // Dialog ở luồng nền; `apply_dialog_results` áp dụng
                    // thư mục mới trên luồng UI khi có kết quả.
                    let start = match self.dialogs.lock() {
                        Ok(mut dialogs) if !dialogs.output_busy => {
                            dialogs.output_busy = true;
                            true
                        }
                        _ => false,
                    };
                    if start {
                        let dialogs = Arc::clone(&self.dialogs);
                        let rt = Arc::clone(&self.rt);
                        let ctx = self.egui_ctx.clone();
                        let dir = self.output_dir.clone();
                        self.rt.spawn(async move {
                            let picked = rt
                                .spawn_blocking(move || {
                                    rfd::FileDialog::new().set_directory(&dir).pick_folder()
                                })
                                .await
                                .ok()
                                .flatten();
                            if let Ok(mut slot) = dialogs.lock() {
                                slot.output_busy = false;
                                if picked.is_some() {
                                    slot.output_dir = picked;
                                }
                            }
                            ctx.request_repaint();
                        });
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
            }
            // Ngoài khối `changed()`: changed và lost_focus không bao giờ
            // cùng đúng một frame. Chỉ ghi đĩa khi rời ô nhập.
            d.changed |= resp.lost_focus();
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
                "cookies_file",
                r"C:\Users\ten\cookies.txt",
                "cookies.txt",
                &["txt"],
                pal,
                &self.dialogs,
                &self.rt,
                &self.egui_ctx,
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
                if let Ok(mut t) = self.tools.lock() {
                    t.ytdlp_update = UpdateCheck::Idle;
                    // Không để mốc của đợt kiểm tra kênh cũ sống lại qua sync.
                    t.ytdlp_last_check_at = 0;
                }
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
                "ytdlp_path",
                "yt-dlp.exe",
                "yt-dlp",
                EXE_EXT,
                pal,
                &self.dialogs,
                &self.rt,
                &self.egui_ctx,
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
                "ffmpeg_path",
                "ffmpeg.exe",
                "ffmpeg",
                EXE_EXT,
                pal,
                &self.dialogs,
                &self.rt,
                &self.egui_ctx,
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
        self.sync_tool_state_to_settings();
        self.apply_dialog_results();
        self.collect_finished(false);
        self.resume_waiting_downloads();
        // Lượt dán/import treo lúc đang lấy đợt khác: chạy lại ngay khi đợt
        // xong (khung hình do repaint 250ms lúc đang lấy thông tin nuôi).
        if pending_fetch_due(
            self.pending_fetch,
            self.fetching.load(Ordering::Relaxed),
        ) {
            self.pending_fetch = false;
            self.fetch_all();
        }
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
        // Đợt dò công cụ chạm lúc đang cài phải dừng: dò lại khi mọi công cụ
        // hết Working để lựa chọn mới (đường dẫn/kênh) không bị đợt cài cũ
        // ghi đè. Đang cài thì hẹn khung hình sau (tiến trình tải vẫn repaint).
        if self.pending_tool_resolve.load(Ordering::Relaxed) {
            let any_working = match self.tools.lock() {
                Ok(t) => Some(
                    matches!(t.ytdlp_status, ToolStatus::Working(_, _))
                        || matches!(t.ffmpeg_status, ToolStatus::Working(_, _))
                        || matches!(t.js_status, ToolStatus::Working(_, _)),
                ),
                Err(_) => None,
            };
            match any_working {
                Some(false) => {
                    self.pending_tool_resolve.store(false, Ordering::Relaxed);
                    self.resolve_tools();
                }
                Some(true) => ctx.request_repaint_after(REPAINT_INTERVAL),
                // Khoá hỏng (panic ở nơi khác): bỏ cờ thay vì lặp mỗi khung.
                None => self.pending_tool_resolve.store(false, Ordering::Relaxed),
            }
        }
        // Yêu cầu refresh codec còn chờ từ lúc đang lấy thông tin: đợt cũ
        // xong mới khởi chạy, ngay trên luồng UI nên không đua với đợt mới.
        if !self.fetching.load(Ordering::Relaxed) {
            if let Some((ytdlp, opts)) = self.pending_codec_refresh.take() {
                if !Self::spawn_codec_refresh(
                    Arc::clone(&self.rt),
                    Arc::clone(&self.cards),
                    Arc::clone(&self.manager),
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
        // Chụp thẻ+job một lần cho cả khung: `ui` dùng lại ảnh chụp này thay
        // vì khoá và quét lại. Còn phiên tải gắn với thẻ thì chạy tiếp để thu
        // kết quả (kể cả job vừa xong ngay sau lần thu ở trên).
        let cards_snapshot: Vec<Arc<Card>> = self
            .cards
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        let jobs_snapshot = self.jobs_snapshot(&cards_snapshot);
        let pending = cards_snapshot.iter().any(|c| {
            !c.saved
                && c.job
                    .as_ref()
                    .and_then(|id| jobs_snapshot.get(id))
                    .is_some_and(|j| {
                        matches!(
                            j.status,
                            JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging
                        ) || (j.status == JobStatus::Done && j.path.is_some())
                    })
        });
        self.frame_snapshot = Some((cards_snapshot, jobs_snapshot));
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
        // Kênh đã cài/mốc kiểm tra từ task nền phải vào settings trước khi lưu.
        self.sync_tool_state_to_settings();
        self.save_settings();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Ảnh chụp do `logic` chụp đầu khung; khung không qua logic (hiếm)
        // thì chụp tại đây.
        let (cards_snapshot, jobs_snapshot) = match self.frame_snapshot.take() {
            Some(snap) => snap,
            None => {
                let cards_snapshot: Vec<Arc<Card>> = self
                    .cards
                    .lock()
                    .map(|c| c.clone())
                    .unwrap_or_default();
                let jobs_snapshot = self.jobs_snapshot(&cards_snapshot);
                (cards_snapshot, jobs_snapshot)
            }
        };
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
        window::set_title_bar_dark(self.effective_theme == egui::Theme::Dark);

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
                            self.drop_thumbnails(&thumbs);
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
/// `exts` rỗng nghĩa là không lọc theo đuôi file. Dialog chạy ở luồng nền;
/// kết quả mang `pick_id` của ô này và được tiêu thụ ở lần vẽ sau.
#[allow(clippy::too_many_arguments)] // nhóm tham số dialog nền đi cùng nhau
fn path_field(
    ui: &mut egui::Ui,
    value: &mut Option<String>,
    pick_id: &str,
    hint: &str,
    filter_name: &str,
    exts: &[&str],
    pal: &Palette,
    dialogs: &Arc<Mutex<DialogSlots>>,
    rt: &Arc<tokio::runtime::Runtime>,
    egui_ctx: &egui::Context,
) -> PathEdit {
    let mut text = value.clone().unwrap_or_default();
    let mut edit = PathEdit {
        changed: false,
        committed: false,
    };
    if let Ok(mut slot) = dialogs.lock() {
        if let Some((id, path)) = slot.path_pick.take() {
            if id == pick_id {
                text = path.to_string_lossy().to_string();
                edit.changed = true;
                edit.committed = true;
            } else {
                slot.path_pick = Some((id, path));
            }
        }
    }
    let resp = text_field(ui, &mut text, hint, pal);
    edit.changed |= resp.changed();
    edit.committed |= resp.lost_focus();
    if ui.add(pill_button("Chọn file…")).clicked() {
        let start = match dialogs.lock() {
            Ok(mut slot) if !slot.path_busy => {
                slot.path_busy = true;
                true
            }
            _ => false,
        };
        if start {
            let dialogs = Arc::clone(dialogs);
            let rt = Arc::clone(rt);
            let ctx = egui_ctx.clone();
            let pick_id = pick_id.to_string();
            let filter_name = filter_name.to_string();
            let exts: Vec<String> = exts.iter().map(|e| e.to_string()).collect();
            let spawn_rt = Arc::clone(&rt);
            spawn_rt.spawn(async move {
                let picked = rt
                    .spawn_blocking(move || {
                        let mut dialog = rfd::FileDialog::new();
                        if !exts.is_empty() {
                            let refs: Vec<&str> = exts.iter().map(String::as_str).collect();
                            dialog = dialog.add_filter(&filter_name, &refs);
                        }
                        dialog.pick_file()
                    })
                    .await
                    .ok()
                    .flatten();
                if let Ok(mut slot) = dialogs.lock() {
                    slot.path_busy = false;
                    if let Some(path) = picked {
                        slot.path_pick = Some((pick_id, path));
                    }
                }
                ctx.request_repaint();
            });
        }
    }
    if edit.changed {
        *value = Some(text);
    }
    edit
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

/// Thẻ vừa xoá có phải thẻ "đang lấy thông tin" cuối cùng không. Chỉ xét khi
/// chính nó đang chờ: xoá thẻ đã sẵn sàng không được huỷ đợt làm mới codec
/// (đợt đó cũng dùng cờ `fetching` nhưng không có thẻ `Loading`).
fn removed_last_loading_card(removed: &Card, rest: &[Arc<Card>]) -> bool {
    removed.state == CardState::Loading && !rest.iter().any(|c| c.state == CardState::Loading)
}

/// Lượt lấy thông tin treo (dán/import lúc đợt khác đang chạy) chỉ được
/// khởi chạy lại khi đợt hiện tại đã xong — không mất trigger, không chồng đợt.
fn pending_fetch_due(pending: bool, fetching: bool) -> bool {
    pending && !fetching
}

/// Lấy tối đa `want` mục từ ngân sách còn lại, không bao giờ xuống âm.
fn take_entry_budget(budget: &AtomicUsize, want: usize) -> usize {
    let mut remaining = budget.load(Ordering::SeqCst);
    loop {
        let take = want.min(remaining);
        if take == 0 {
            return 0;
        }
        match budget.compare_exchange(
            remaining,
            remaining - take,
            Ordering::SeqCst,
            Ordering::SeqCst,
        ) {
            Ok(_) => return take,
            Err(actual) => remaining = actual,
        }
    }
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
    entry_budget: &Arc<AtomicUsize>,
) -> Vec<(String, Result<info::Probe, String>)> {
    let ytdlp = ytdlp.to_path_buf();
    run_with_concurrency(urls.iter().cloned(), FETCH_CONCURRENCY, cancel, |url| {
        let ytdlp = ytdlp.clone();
        let entry_budget = Arc::clone(entry_budget);
        let mut opts = opts.clone();
        opts.single = wants_single_video(&url, mode);
        async move {
            let result = info::probe(&ytdlp, &url, &opts)
                .await
                .map(|mut probe| {
                    // Cắt entry ngay khi về theo ngân sách chung của đợt:
                    // hàng nghìn playlist không giữ entry trong bộ nhớ chờ splice.
                    if let info::Probe::Playlist(list) = &mut probe {
                        let keep = take_entry_budget(&entry_budget, list.entries.len());
                        list.entries.truncate(keep);
                    }
                    probe
                })
                .map_err(|e| e.to_string());
            (url, result)
        }
    })
    .await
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

/// Kết quả `is_file` còn hạn trong cache: `Some` khi còn trong TTL, `None`
/// khi chưa có/hết hạn — nơi gọi kiểm tra lại ở nền thay vì chạm đĩa ngay
/// trên luồng UI.
/// Địa chỉ IP thuộc mạng riêng/local — thumbnail từ nguồn ngoài không được
/// trỏ vào đây (LAN của người dùng) dù là IP literal hay tên tự phân giải.
fn ip_is_private(ip: &std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                // Các dải `is_private` của std không phủ: "this host" 0/8,
                // CGNAT 100.64/10, 192.0.0/24, benchmark 198.18/15, reserved 240/4.
                || o[0] == 0
                || (o[0] == 100 && (64..=127).contains(&o[1]))
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
            {
                return true;
            }
            // Địa chỉ mapped/compatible (::ffff:127.0.0.1) nối tới IPv4 thật
            // bên dưới OS — phải xét như IPv4, không xét như IPv6 riêng.
            if let Some(v4) = v6.to_ipv4() {
                return ip_is_private(&IpAddr::V4(v4));
            }
            let seg = v6.segments();
            // Site-local cũ fec0::/10 và dải documentation 2001:db8::/32 không route ra ngoài.
            (seg[0] & 0xffc0) == 0xfec0 || (seg[0] == 0x2001 && seg[1] == 0x0db8)
        }
    }
}

/// Host của URL thumbnail có được phép tải không: chặn IP riêng/local dạng
/// literal và các tên local (`localhost`, `*.local`). Tên miền công khai
/// còn phải qua kiểm tra DNS ở `thumbnail_url_allowed`.
fn thumbnail_host_allowed(host: &str) -> bool {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    let bare = lower
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(&lower);
    if bare.is_empty() {
        return false;
    }
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return !ip_is_private(&ip);
    }
    !(bare == "localhost" || bare.ends_with(".localhost") || bare.ends_with(".local"))
}

/// URL thumbnail có được tải không: chỉ http/https, host không thuộc mạng
/// riêng/local, và mọi địa chỉ DNS của host đều là địa chỉ công khai.
/// Trả về các địa chỉ đã kiểm tra để nơi gọi nối đúng chúng (chống DNS
/// rebinding: phân giải lại lúc nối có thể ra địa chỉ riêng khác).
async fn thumbnail_url_allowed(url: &str) -> Option<Vec<std::net::SocketAddr>> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    if !thumbnail_host_allowed(host) {
        return None;
    }
    let port = parsed.port_or_known_default().unwrap_or(443);
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Some(vec![std::net::SocketAddr::new(ip, port)]);
    }
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port)).await.ok()?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| ip_is_private(&a.ip())) {
        return None;
    }
    Some(addrs)
}

/// Client nối đúng các địa chỉ đã kiểm tra cho host này: reqwest không
/// phân giải lại tên nên DNS đổi đáp án giữa kiểm tra và nối không lọt được.
fn pinned_client(host: &str, addrs: &[std::net::SocketAddr]) -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
        .resolve_to_addrs(host, addrs)
        .build()
        .ok()
}

fn cached_file_exists(
    cache: &HashMap<PathBuf, (bool, std::time::Instant)>,
    path: &Path,
    now: std::time::Instant,
    ttl: std::time::Duration,
) -> Option<bool> {
    cache
        .get(path)
        .filter(|(_, at)| now.duration_since(*at) < ttl)
        .map(|(exists, _)| *exists)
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
    // URL thumbnail do trang ngoài cấp và được tải tự động khi vẽ thẻ:
    // không để nó trỏ vào mạng riêng/local của người dùng, kể cả qua
    // chuyển hướng — tự đi từng bước chuyển hướng và kiểm tra mỗi đích.
    let mut current_url = url.clone();
    let mut hops = 0usize;
    let mut resp = loop {
        let Some(addrs) = thumbnail_url_allowed(&current_url).await else {
            return false;
        };
        // IP literal đã kiểm tra ở trên thì nối thẳng; tên miền phải nối
        // đúng các địa chỉ vừa kiểm tra qua client ghim (xem `pinned_client`).
        let request_client = match reqwest::Url::parse(&current_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
        {
            Some(host) if host.parse::<std::net::IpAddr>().is_ok() => client.clone(),
            Some(host) => match pinned_client(&host, &addrs) {
                Some(c) => c,
                None => return false,
            },
            None => return false,
        };
        let r = match request_client.get(&current_url).send().await {
            Ok(r) => r,
            Err(_) => return false,
        };
        if !r.status().is_redirection() {
            break r;
        }
        // Quá 5 bước chuyển hướng thì bỏ qua như một URL hỏng.
        hops += 1;
        if hops > 5 {
            return false;
        }
        let Some(location) = r
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
        else {
            return false;
        };
        let Ok(base) = reqwest::Url::parse(&current_url) else {
            return false;
        };
        let Ok(next) = base.join(&location) else {
            return false;
        };
        current_url = next.to_string();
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

/// Đường dẫn công cụ riêng đã có file nhưng chưa được chạy thử (chưa có
/// phiên bản) — không dùng cho tới khi người dùng bấm “Kiểm tra đường dẫn”.
fn custom_tool_unprobed(has_custom: bool, version: Option<&str>) -> bool {
    has_custom && version.is_none()
}

/// Bỏ bớt thẻ cũ để tổng số thẻ (hiện có + đợt mới) không vượt trần: ưu tiên
/// thẻ đã tải xong (đã vào lịch sử), rồi thẻ không còn phiên tải đang chạy.
/// Trả về các thẻ đã bỏ; thẻ đang chạy được giữ nguyên.
fn drop_to_card_cap(
    cards: &mut Vec<Arc<Card>>,
    pending_len: usize,
    cap: usize,
    statuses: &HashMap<String, JobStatus>,
) -> Vec<Arc<Card>> {
    fn is_active(card: &Card, statuses: &HashMap<String, JobStatus>) -> bool {
        match &card.job {
            Some(id) => matches!(
                statuses.get(id),
                Some(JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging)
            ),
            None => false,
        }
    }
    let mut dropped = Vec::new();
    while cards.len() + pending_len > cap {
        let pos = cards
            .iter()
            .position(|c| c.saved)
            .or_else(|| cards.iter().position(|c| !is_active(c, statuses)));
        match pos {
            Some(pos) => dropped.push(cards.remove(pos)),
            None => break,
        }
    }
    dropped
}

/// Thẻ có được làm mới định dạng sau khi đổi codec không: chưa tải, đã lưu,
/// hoặc job đã kết thúc bằng lỗi/huỷ (thử lại sẽ dùng `selected` cũ nên phải
/// làm mới). Job đang chạy/chờ/xong-chưa-lưu thì giữ nguyên.
fn refresh_allowed(job: Option<&str>, saved: bool, status: Option<JobStatus>) -> bool {
    match job {
        None => true,
        Some(_) => {
            saved || matches!(status, Some(JobStatus::Error | JobStatus::Cancelled))
        }
    }
}

/// Thay thẻ placeholder của playlist bằng thẻ của từng mục, tôn trọng ngân
/// sách thẻ của cả đợt và danh sách URL đã có thẻ. Trả về số mục bị cắt vì
/// hết ngân sách. Playlist rỗng/không còn thẻ placeholder thì giữ nguyên.
fn splice_playlist_entries(
    cards: &mut Vec<Arc<Card>>,
    existing: &mut HashSet<String>,
    url: &str,
    entries: &[info::PlaylistEntry],
    budget: &mut usize,
) -> usize {
    if entries.is_empty() {
        return 0;
    }
    let Some(pos) = cards.iter().position(|c| c.url == url) else {
        return 0;
    };
    existing.remove(url);
    let mut new_cards: Vec<Arc<Card>> = Vec::new();
    let mut truncated = 0usize;
    for entry in entries {
        if !existing.insert(entry.url.clone()) {
            continue;
        }
        if *budget == 0 {
            truncated += 1;
            continue;
        }
        *budget -= 1;
        let mut card = Card::new(entry.url.clone());
        card.title = entry.title.clone();
        new_cards.push(Arc::new(card));
    }
    cards.splice(pos..pos + 1, new_cards);
    truncated
}

fn apply_info(
    cards: &Arc<Mutex<Vec<Arc<Card>>>>,
    url: &str,
    mi: &info::MediaInfo,
    refresh_only: bool,
    manager: Option<&JobManager>,
) {
    let Ok(mut cs) = cards.lock() else {
        return;
    };
    let Some(card) = cs.iter_mut().find(|c| c.url == url) else {
        return;
    };
    // Refresh codec về trễ không được đè thẻ đã bắt đầu tải hoặc đã tải xong
    // trong lúc probe còn chạy — kiểm tra ngay dưới khoá, không phải lúc nhặt URL.
    if refresh_only {
        let status = card
            .job
            .as_deref()
            .and_then(|id| manager.and_then(|m| m.status_of(id)));
        if !matches!(card.state, CardState::Ready)
            || !refresh_allowed(card.job.as_deref(), card.saved, status)
        {
            return;
        }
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
        };
        apply_info(&cards, "https://khong-co.com/y", &mi, false, None);
        assert_eq!(cards.lock().unwrap().len(), 1);
        apply_info(&cards, "https://a.com/x", &mi, false, None);
        let cs = cards.lock().unwrap();
        let card = &cs[0];
        assert_eq!(card.title, "Tiêu đề");
        assert_eq!(card.selected.as_deref(), Some("137"));
        assert_eq!(card.formats.len(), 1);
        assert!(matches!(card.state, CardState::Ready));
    }

    #[test]
    fn refresh_allowed_covers_terminal_jobs() {
        // Đổi codec: thẻ chưa tải, đã lưu, hoặc job đã kết thúc (lỗi/huỷ — bấm
        // thử lại sẽ dùng selected cũ) đều được làm mới; job đang chạy thì giữ.
        assert!(refresh_allowed(None, false, None));
        assert!(refresh_allowed(Some("j"), true, Some(JobStatus::Downloading)));
        assert!(refresh_allowed(Some("j"), false, Some(JobStatus::Error)));
        assert!(refresh_allowed(Some("j"), false, Some(JobStatus::Cancelled)));
        assert!(!refresh_allowed(Some("j"), false, Some(JobStatus::Downloading)));
        assert!(!refresh_allowed(Some("j"), false, Some(JobStatus::Queued)));
        assert!(!refresh_allowed(Some("j"), false, Some(JobStatus::Merging)));
        assert!(!refresh_allowed(Some("j"), false, Some(JobStatus::Done)));
        assert!(!refresh_allowed(Some("j"), false, None));
    }

    fn splice_test_card(url: &str, title: &str) -> Arc<Card> {
        let mut c = Card::new(url.to_string());
        c.title = title.into();
        Arc::new(c)
    }

    fn splice_test_entry(url: &str, title: &str) -> info::PlaylistEntry {
        info::PlaylistEntry {
            url: url.into(),
            title: title.into(),
        }
    }

    #[test]
    fn splice_playlist_entries_respects_budget_and_duplicates() {
        let mut cards = vec![
            splice_test_card("playlist", "Playlist"),
            splice_test_card("https://a.com/old", "Có sẵn"),
        ];
        let mut existing: HashSet<String> = cards.iter().map(|c| c.url.clone()).collect();
        let entries = vec![
            splice_test_entry("https://a.com/old", "trùng thẻ cũ"),
            splice_test_entry("https://a.com/b", "B"),
            splice_test_entry("https://a.com/c", "C"),
            splice_test_entry("https://a.com/b", "B trùng trong playlist"),
        ];
        let mut budget = 1usize;
        let truncated =
            splice_playlist_entries(&mut cards, &mut existing, "playlist", &entries, &mut budget);
        let urls: Vec<&str> = cards.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(urls, ["https://a.com/b", "https://a.com/old"]);
        assert_eq!(cards[0].title, "B");
        assert_eq!(truncated, 1);
        assert_eq!(budget, 0);
    }

    #[test]
    fn splice_playlist_entries_leaves_cards_when_unknown_or_empty() {
        let mut cards = vec![splice_test_card("playlist", "Playlist")];
        let mut existing: HashSet<String> = cards.iter().map(|c| c.url.clone()).collect();
        let entries = vec![splice_test_entry("https://a.com/b", "B")];
        let mut budget = 5usize;
        assert_eq!(
            splice_playlist_entries(&mut cards, &mut existing, "khong-co", &entries, &mut budget),
            0
        );
        assert_eq!(
            splice_playlist_entries(&mut cards, &mut existing, "playlist", &[], &mut budget),
            0
        );
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].url, "playlist");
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
        };
        // Refresh codec về trễ: thẻ đang tải phải giữ nguyên lựa chọn cũ.
        apply_info(&cards, "https://a.com/x", &mi, true, None);
        {
            let cs = cards.lock().unwrap();
            assert_eq!(cs[0].title, "cũ");
            assert_eq!(cs[0].selected.as_deref(), Some("999"));
        }
        // Áp thông tin thường (fetch ban đầu) vẫn ghi đè.
        apply_info(&cards, "https://a.com/x", &mi, false, None);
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
    fn fetch_is_cancelled_only_with_the_last_loading_card() {
        let loading = Card::new("https://a.com/1".into());
        let mut ready = Card::new("https://a.com/2".into());
        ready.state = CardState::Ready;
        let other = Arc::new(Card::new("https://a.com/3".into()));

        assert!(removed_last_loading_card(&loading, &[]));
        assert!(removed_last_loading_card(&loading, &[Arc::new(ready.clone())]));
        assert!(!removed_last_loading_card(&loading, &[other]));
        // Đang làm mới codec: xoá thẻ sẵn sàng không được huỷ đợt đó.
        assert!(!removed_last_loading_card(&ready, &[]));
    }

    #[test]
    fn pending_fetch_due_only_when_not_fetching() {
        assert!(pending_fetch_due(true, false));
        assert!(!pending_fetch_due(true, true));
        assert!(!pending_fetch_due(false, false));
    }

    #[test]
    fn entry_budget_take_never_goes_negative() {
        let budget = AtomicUsize::new(3);
        assert_eq!(take_entry_budget(&budget, 2), 2);
        assert_eq!(take_entry_budget(&budget, 5), 1);
        assert_eq!(take_entry_budget(&budget, 1), 0);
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
        // Chưa có trong cache → None (nơi gọi sẽ kiểm tra ở nền).
        assert_eq!(cached_file_exists(&cache, &path, now, ttl), None);
        cache.insert(path.clone(), (true, now));
        std::fs::remove_file(&path).unwrap();
        // Trong TTL: dùng kết quả cũ, không chạm đĩa.
        assert_eq!(cached_file_exists(&cache, &path, now, ttl), Some(true));
        // Hết TTL: hết hạn → None để kiểm tra lại ở nền.
        assert_eq!(
            cached_file_exists(&cache, &path, now + Duration::from_secs(11), ttl),
            None
        );
        let _ = std::fs::remove_file(&path);
    }

    fn cap_test_card(url: &str, saved: bool, job: Option<&str>) -> Arc<Card> {
        let mut card = Card::new(url.to_string());
        card.saved = saved;
        card.job = job.map(str::to_string);
        Arc::new(card)
    }

    #[test]
    fn drop_to_card_cap_drops_saved_then_idle_but_keeps_active() {
        let mut statuses: HashMap<String, JobStatus> = HashMap::new();
        statuses.insert("run".to_string(), JobStatus::Downloading);
        statuses.insert("done".to_string(), JobStatus::Done);
        let mut cards = vec![
            cap_test_card("active", false, Some("run")),
            cap_test_card("saved", true, Some("done")),
            cap_test_card("ready", false, None),
        ];
        // Tổng 4 > trần 2: bỏ thẻ saved trước, rồi thẻ sẵn sàng không-job.
        let dropped = drop_to_card_cap(&mut cards, 1, 2, &statuses);
        let dropped_urls: Vec<&str> = dropped.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(dropped_urls, ["saved", "ready"]);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].url, "active");
    }

    #[test]
    fn drop_to_card_cap_keeps_all_active_cards() {
        let mut statuses: HashMap<String, JobStatus> = HashMap::new();
        statuses.insert("a".to_string(), JobStatus::Downloading);
        statuses.insert("b".to_string(), JobStatus::Queued);
        let mut cards = vec![
            cap_test_card("a", false, Some("a")),
            cap_test_card("b", false, Some("b")),
        ];
        let dropped = drop_to_card_cap(&mut cards, 1, 2, &statuses);
        assert!(dropped.is_empty());
        assert_eq!(cards.len(), 2);
    }

    #[test]
    fn thumbnail_host_rejects_private_and_local_hosts() {
        for host in [
            "127.0.0.1",
            "192.168.1.1",
            "10.0.0.5",
            "172.16.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "::1",
            "localhost",
            "foo.localhost",
            "printer.local",
            "",
            // IPv4-mapped IPv6 trỏ vào loopback/LAN: OS nối tới IPv4 thật.
            "::ffff:127.0.0.1",
            "::ffff:7f00:1",
            "::ffff:192.168.1.1",
            // Dải không phải địa chỉ public toàn cầu.
            "100.64.1.5",
            "0.1.2.3",
            "192.0.0.9",
            "198.18.0.5",
            "240.0.0.1",
        ] {
            assert!(!thumbnail_host_allowed(host), "{host}");
        }
        assert!(thumbnail_host_allowed("8.8.8.8"));
        assert!(thumbnail_host_allowed("::ffff:8.8.8.8"));
        assert!(thumbnail_host_allowed("172.32.0.1"));
        assert!(thumbnail_host_allowed("i.ytimg.com"));
    }

    #[tokio::test]
    async fn thumbnail_url_rejects_local_targets() {
        for url in [
            "http://127.0.0.1/x.jpg",
            "http://192.168.1.10/x.jpg",
            "http://localhost/x.jpg",
            "file:///etc/passwd",
            "http://[::ffff:127.0.0.1]/x.jpg",
        ] {
            assert!(thumbnail_url_allowed(url).await.is_none(), "{url}");
        }
        assert!(thumbnail_url_allowed("https://8.8.8.8/x.jpg").await.is_some());
    }

    #[test]
    fn custom_ytdlp_is_unprobed_until_version_known() {
        assert!(custom_tool_unprobed(true, None));
        assert!(!custom_tool_unprobed(true, Some("2026.01.01")));
        assert!(!custom_tool_unprobed(false, None));
    }
}