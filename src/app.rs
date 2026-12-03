//! Giao diện người dùng (egui): nhập URL, xem thẻ video, tải về, cài đặt công cụ.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use egui::{Color32, RichText, Stroke, Vec2};
use futures_util::stream::{self, StreamExt};

use crate::download::{DownloadOptions, FormatMode, JobManager, JobStatus, ToolConfig};
use crate::settings::{CookieSource, Mp3Quality, Settings, ThemeMode};
use crate::{clipboard, ffmpeg, info, paths, ytdlp};

/// Cỡ chữ phụ dùng thống nhất cho mọi thông tin phụ.
const SIZE_SECONDARY: f32 = 12.5;
/// Kích thước ảnh thumbnail trên thẻ video.
const THUMB_SIZE: Vec2 = Vec2::new(120.0, 80.0);
/// Bề rộng tối đa của cột nội dung.
const MAX_CONTENT_WIDTH: f32 = 760.0;
/// Chu kỳ yêu cầu vẽ lại giao diện (250 ms) để tiến trình tải tự cập nhật.
const REPAINT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);
/// Số video lấy thông tin song song.
const FETCH_CONCURRENCY: usize = 4;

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
    /// Nền nhạt cho trạng thái thành công / lỗi.
    success_soft: Color32,
    error_soft: Color32,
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
            success_soft: Color32::from_rgb(228, 244, 234),
            error_soft: Color32::from_rgb(252, 233, 233),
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
            success_soft: Color32::from_rgb(30, 56, 40),
            error_soft: Color32::from_rgb(66, 36, 36),
        }
    }
}

/// Thông báo nhỏ hiển thị dưới thanh điều khiển (dùng chung giữa UI và task nền).
#[derive(Clone, Default)]
struct Notice(Arc<Mutex<Option<(String, bool)>>>);

impl Notice {
    fn set(&self, text: impl Into<String>, is_error: bool) {
        if let Ok(mut n) = self.0.lock() {
            *n = Some((text.into(), is_error));
        }
    }

    fn clear(&self) {
        if let Ok(mut n) = self.0.lock() {
            *n = None;
        }
    }

    fn get(&self) -> Option<(String, bool)> {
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
    url: String,
    title: String,
    thumbnail: String,
    duration: Option<f64>,
    uploader: String,
    formats: Vec<info::FormatOption>,
    selected: Option<String>,
    state: CardState,
    job: Option<String>,
    /// Được tick trong danh sách playlist hay không.
    chosen: bool,
}

impl Card {
    fn new(url: String) -> Self {
        Self {
            url,
            title: String::new(),
            thumbnail: String::new(),
            duration: None,
            uploader: String::new(),
            formats: Vec::new(),
            selected: None,
            state: CardState::Loading,
            job: None,
            chosen: true,
        }
    }
}

/// Các hành động thu thập trong lúc vẽ danh sách thẻ, áp dụng sau khi vẽ xong
/// (tránh khoá lồng nhau).
#[derive(Default)]
struct CardActions {
    select: Option<(usize, String)>,
    toggle_chosen: Option<usize>,
    start: Option<(String, String, Option<String>)>,
    cancel: Option<String>,
    reveal: Option<PathBuf>,
    save_as: Option<(PathBuf, String)>,
    /// Xoá thẻ khỏi danh sách.
    remove: Option<usize>,
    /// Lấy thông tin lại cho một URL bị lỗi.
    retry_fetch: Option<String>,
}

#[derive(Clone)]
enum ToolStatus {
    Unknown,
    Missing,
    Ready,
    Working(u64, u64),
    Failed(String),
}

struct ToolState {
    ytdlp_path: Option<PathBuf>,
    ytdlp_version: Option<String>,
    ytdlp_status: ToolStatus,
    ffmpeg_path: Option<PathBuf>,
    ffmpeg_version: Option<String>,
    ffmpeg_status: ToolStatus,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            ytdlp_path: None,
            ytdlp_version: None,
            ytdlp_status: ToolStatus::Unknown,
            ffmpeg_path: None,
            ffmpeg_version: None,
            ffmpeg_status: ToolStatus::Unknown,
        }
    }
}

pub struct App {
    rt: Arc<tokio::runtime::Runtime>,
    client: reqwest::Client,
    settings: Settings,
    output_dir: PathBuf,
    url_input: String,
    mode: FormatMode,
    cards: Arc<Mutex<Vec<Card>>>,
    tools: Arc<Mutex<ToolState>>,
    thumbs: Arc<Mutex<HashMap<String, Arc<[u8]>>>>,
    manager: Arc<JobManager>,
    show_settings: bool,
    fetching: Arc<AtomicBool>,
    notice: Notice,
    /// Menu ngữ cảnh của ô nhập URL đang mở hay không.
    ctx_menu_open: bool,
    /// Vị trí mở menu ngữ cảnh (toạ độ toàn màn hình).
    ctx_menu_pos: egui::Pos2,
    /// Nội dung ô nhập ở lần vẽ trước — dùng phát hiện thao tác dán.
    last_url_input: String,
    /// Cần tự lấy thông tin (dán link, bấm nút, Ctrl+Enter).
    pending_fetch: bool,
    /// Chế độ giao diện hiện tại.
    theme: ThemeMode,
    /// Khoảng phạm vi tải trong danh sách, ví dụ "2-5".
    range_input: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Arc<tokio::runtime::Runtime>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let _ = paths::ensure_dirs();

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

        let settings = Settings::load();
        let output_dir = settings.output_dir();
        let theme = settings.theme;

        let manager = Arc::new(JobManager::new(
            rt.clone(),
            ToolConfig {
                ytdlp: ytdlp::find_existing().unwrap_or_else(ytdlp::managed_path),
                ffmpeg: None,
                output_dir: output_dir.clone(),
            },
        ));

        let client = reqwest::Client::builder()
            .user_agent(concat!("rust-yt-dlp-gui/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        let app = Self {
            rt,
            client,
            settings,
            output_dir,
            url_input: String::new(),
            mode: FormatMode::Video,
            cards: Arc::new(Mutex::new(Vec::new())),
            tools: Arc::new(Mutex::new(ToolState::default())),
            thumbs: Arc::new(Mutex::new(HashMap::new())),
            manager,
            show_settings: false,
            fetching: Arc::new(AtomicBool::new(false)),
            notice: Notice::default(),
            ctx_menu_open: false,
            ctx_menu_pos: egui::Pos2::ZERO,
            last_url_input: String::new(),
            pending_fetch: false,
            theme,
            range_input: String::new(),
        };
        app.apply_theme(cc.egui_ctx.clone());
        app.apply_download_options();
        app.resolve_tools();
        app
    }

    // ------------------------------------------------------------------
    // Giao diện: màu sắc và kiểu
    // ------------------------------------------------------------------

    fn palette(&self) -> Palette {
        match self.theme {
            ThemeMode::Light => Palette::light(),
            ThemeMode::Dark => Palette::dark(),
        }
    }

    /// Áp dụng bảng màu + kiểu widget cho cả hai chế độ sáng/tối.
    fn apply_theme(&self, ctx: egui::Context) {
        ctx.set_theme(match self.theme {
            ThemeMode::Light => egui::Theme::Light,
            ThemeMode::Dark => egui::Theme::Dark,
        });
        ctx.style_mut_of(egui::Theme::Light, |s| {
            apply_style(s, &Palette::light());
        });
        ctx.style_mut_of(egui::Theme::Dark, |s| {
            apply_style(s, &Palette::dark());
        });
    }

    fn set_theme(&mut self, theme: ThemeMode, ctx: egui::Context) {
        self.theme = theme;
        self.settings.theme = theme;
        let _ = self.settings.save();
        self.apply_theme(ctx);
    }

    /// Đồng bộ tuỳ chọn tải xuống từ cấu hình sang bộ quản lý job.
    fn apply_download_options(&self) {
        self.manager.set_options(DownloadOptions {
            mp3_quality: self.settings.mp3_quality,
            cookie_source: self.settings.cookie_source,
            filename_template: Settings::trimmed(&self.settings.filename_template),
            proxy: Settings::trimmed(&self.settings.proxy),
            rate_limit: Settings::trimmed(&self.settings.rate_limit),
            embed_subtitles: self.settings.embed_subtitles,
            embed_thumbnail: self.settings.embed_thumbnail,
        });
    }

    // ------------------------------------------------------------------
    // Công cụ: yt-dlp / ffmpeg
    // ------------------------------------------------------------------

    fn resolve_tools(&self) {
        let rt = self.rt.clone();
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        let settings = self.settings.clone();
        let output_dir = self.output_dir.clone();

        rt.spawn(async move {
            // 1. Tìm yt-dlp: tuỳ chọn của người dùng → bản app quản lý → PATH.
            let mut chosen: Option<PathBuf> = None;
            if let Some(p) = settings.ytdlp_path.as_ref().map(PathBuf::from) {
                if p.is_file() {
                    chosen = Some(p);
                }
            }
            if chosen.is_none() {
                chosen = ytdlp::find_existing();
            }
            if chosen.is_none() {
                chosen = ytdlp::find_in_path();
            }

            // 2. Chưa có thì tải bản mới nhất về.
            if chosen.is_none() {
                set_ytdlp_status(&tools, ToolStatus::Working(0, 0));
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
                let tools2 = Arc::clone(&tools);
                let forwarder = tokio::spawn(async move {
                    while let Some((done, total)) = rx.recv().await {
                        set_ytdlp_status(&tools2, ToolStatus::Working(done, total));
                    }
                });
                match ytdlp::install_latest(Some(&tx)).await {
                    Ok(_) => set_ytdlp_status(&tools, ToolStatus::Ready),
                    Err(e) => set_ytdlp_status(&tools, ToolStatus::Failed(e.to_string())),
                }
                let _ = forwarder.await;
                chosen = Some(ytdlp::managed_path());
            }

            if let Some(path) = chosen.clone() {
                let version = ytdlp::version(&path).await.ok();
                if let Ok(mut t) = tools.lock() {
                    t.ytdlp_path = Some(path.clone());
                    t.ytdlp_version = version;
                    if !matches!(t.ytdlp_status, ToolStatus::Failed(_)) {
                        t.ytdlp_status = ToolStatus::Ready;
                    }
                }
            } else if let Ok(mut t) = tools.lock() {
                t.ytdlp_status = ToolStatus::Missing;
            }

            // 3. ffmpeg.
            let mut ffmpeg = settings.ffmpeg_path.as_ref().map(PathBuf::from);
            if ffmpeg.as_ref().map(|p| p.is_file()) != Some(true) {
                ffmpeg = None;
            }
            if ffmpeg.is_none() {
                ffmpeg = ffmpeg::find_existing();
            }
            if ffmpeg.is_none() {
                ffmpeg = ffmpeg::find_in_path();
            }
            let ffmpeg_version = match ffmpeg.as_ref() {
                Some(p) => ffmpeg::version(p).await.ok(),
                None => None,
            };
            if let Ok(mut t) = tools.lock() {
                t.ffmpeg_path = ffmpeg.clone();
                t.ffmpeg_version = ffmpeg_version;
                t.ffmpeg_status = if ffmpeg.is_some() {
                    ToolStatus::Ready
                } else {
                    ToolStatus::Missing
                };
            }

            // 4. Đồng bộ cấu hình cho bộ quản lý tải về.
            manager.set_config(ToolConfig {
                ytdlp: chosen.unwrap_or_else(ytdlp::managed_path),
                ffmpeg,
                output_dir,
            });
        });
    }

    fn update_ytdlp(&mut self) {
        let rt = self.rt.clone();
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        let output_dir = self.output_dir.clone();

        set_ytdlp_status(&tools, ToolStatus::Working(0, 0));
        rt.spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
            let tools2 = Arc::clone(&tools);
            let forwarder = tokio::spawn(async move {
                while let Some((done, total)) = rx.recv().await {
                    set_ytdlp_status(&tools2, ToolStatus::Working(done, total));
                }
            });

            match ytdlp::install_latest(Some(&tx)).await {
                Ok(version) => {
                    set_ytdlp_status(&tools, ToolStatus::Ready);
                    if let Ok(mut t) = tools.lock() {
                        t.ytdlp_path = Some(ytdlp::managed_path());
                        t.ytdlp_version = Some(version);
                    }
                }
                Err(e) => set_ytdlp_status(&tools, ToolStatus::Failed(e.to_string())),
            }
            let _ = forwarder.await;

            let ytdlp_path = tools.lock().ok().and_then(|t| t.ytdlp_path.clone());
            let ffmpeg_path = tools.lock().ok().and_then(|t| t.ffmpeg_path.clone());
            manager.set_config(ToolConfig {
                ytdlp: ytdlp_path.unwrap_or_else(ytdlp::managed_path),
                ffmpeg: ffmpeg_path,
                output_dir,
            });
        });
    }

    fn install_ffmpeg(&mut self) {
        let rt = self.rt.clone();
        let tools = Arc::clone(&self.tools);
        let manager = Arc::clone(&self.manager);
        let output_dir = self.output_dir.clone();

        rt.spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
            let tools2 = Arc::clone(&tools);
            let forwarder = tokio::spawn(async move {
                while let Some((done, total)) = rx.recv().await {
                    if let Ok(mut t) = tools2.lock() {
                        t.ffmpeg_status = ToolStatus::Working(done, total);
                    }
                }
            });

            match ffmpeg::install_latest(Some(&tx)).await {
                Ok(_) => {
                    let path = ffmpeg::managed_path();
                    let version = ffmpeg::version(&path).await.ok();
                    if let Ok(mut t) = tools.lock() {
                        t.ffmpeg_path = Some(path);
                        t.ffmpeg_version = version;
                        t.ffmpeg_status = ToolStatus::Ready;
                    }
                }
                Err(e) => {
                    if let Ok(mut t) = tools.lock() {
                        t.ffmpeg_status = ToolStatus::Failed(e.to_string());
                    }
                }
            }
            let _ = forwarder.await;

            let ytdlp_path = tools.lock().ok().and_then(|t| t.ytdlp_path.clone());
            let ffmpeg_path = tools.lock().ok().and_then(|t| t.ffmpeg_path.clone());
            manager.set_config(ToolConfig {
                ytdlp: ytdlp_path.unwrap_or_else(ytdlp::managed_path),
                ffmpeg: ffmpeg_path,
                output_dir,
            });
        });
    }

    // ------------------------------------------------------------------
    // Tải thông tin video
    // ------------------------------------------------------------------

    fn fetch_all(&mut self) {
        let urls = parse_urls(&self.url_input);
        self.fetch_urls(urls);
    }

    /// Xoá các thẻ không còn phiên tải đang chạy (giữ lại thẻ đang tải).
    fn clear_idle_cards(&mut self) {
        let Ok(mut cards) = self.cards.lock() else {
            return;
        };
        let manager = &self.manager;
        cards.retain(|c| match &c.job {
            Some(id) => manager
                .find(id)
                .map(|j| {
                    matches!(
                        j.status,
                        JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging
                    )
                })
                .unwrap_or(false),
            None => false,
        });
    }

    /// Xoá một thẻ; nếu đang tải thì huỷ phiên tải trước.
    fn remove_card(&mut self, idx: usize) {
        let job_id = {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            if idx >= cards.len() {
                return;
            }
            cards.remove(idx).job
        };
        if let Some(id) = job_id {
            if self
                .manager
                .find(&id)
                .map(|j| j.status != JobStatus::Done)
                .unwrap_or(false)
            {
                self.manager.cancel(&id);
            }
        }
    }

    fn fetch_urls(&mut self, urls: Vec<String>) {
        if urls.is_empty() {
            self.notice.set("Chưa nhập URL nào hợp lệ", true);
            return;
        }

        let ytdlp = self.tools.lock().ok().and_then(|t| t.ytdlp_path.clone());
        let Some(ytdlp) = ytdlp else {
            self.notice.set(
                "yt-dlp chưa sẵn sàng — mở Cài đặt và bấm \"Cập nhật yt-dlp\"",
                true,
            );
            return;
        };

        // Xoá thông báo cũ (trước đây lỗi cũ đọng lại mãi sau khi lấy thành công).
        self.notice.clear();

        // Giữ lại toàn bộ thẻ đang có (kể cả thẻ đang tải) và bỏ qua URL đã có thẻ.
        let pending: Vec<String> = {
            let Ok(cards) = self.cards.lock() else {
                return;
            };
            urls.iter()
                .filter(|u| !cards.iter().any(|c| c.url == **u))
                .cloned()
                .collect()
        };
        if pending.is_empty() {
            self.notice.set("Những URL này đã có trong danh sách", false);
            return;
        }

        // Tạo thẻ ngay để người dùng thấy trạng thái "Đang lấy thông tin…".
        {
            let Ok(mut cards) = self.cards.lock() else {
                return;
            };
            for url in &pending {
                cards.push(Card::new(url.clone()));
            }
        }

        self.fetching.store(true, Ordering::Relaxed);

        let rt = self.rt.clone();
        let cards = Arc::clone(&self.cards);
        let thumbs = Arc::clone(&self.thumbs);
        let client = self.client.clone();
        let fetching = Arc::clone(&self.fetching);
        let notice = self.notice.clone();
        let cookies = self.settings.cookie_source;

        rt.spawn(async move {
            // 1. Mở rộng playlist (nhiều lệnh cùng lúc).
            let playlists = expand_playlists(&ytdlp, &pending, cookies).await;

            // 2. Thay thẻ placeholder của playlist bằng từng video trong đó.
            if let Ok(mut cs) = cards.lock() {
                for (playlist_url, entries) in &playlists {
                    if entries.is_empty() {
                        continue;
                    }
                    if let Some(pos) = cs.iter().position(|c| c.url == *playlist_url) {
                        let new_cards: Vec<Card> =
                            entries.iter().map(|u| Card::new(u.clone())).collect();
                        cs.splice(pos..pos + 1, new_cards);
                    }
                }
            }

            // 3. Danh sách video cần lấy thông tin.
            let mut targets: Vec<String> = Vec::new();
            for u in &pending {
                if !u.contains("list=") {
                    targets.push(u.clone());
                }
            }
            for (playlist_url, entries) in &playlists {
                if entries.is_empty() {
                    // Không mở rộng được → coi như một video bình thường.
                    targets.push(playlist_url.clone());
                } else {
                    for e in entries {
                        targets.push(e.clone());
                    }
                }
            }

            // 4. Lấy thông tin song song — 4 video cùng lúc.
            let mut ok_count = 0usize;
            let mut failed = 0usize;
            let jobs = stream::iter(targets).map(|url| {
                let ytdlp = ytdlp.clone();
                let client = client.clone();
                let thumbs = thumbs.clone();
                let cards = cards.clone();
                async move {
                    let result = match info::fetch(&ytdlp, &url, cookies).await {
                        Ok(mi) => {
                            // Tải ảnh thumbnail.
                            if !mi.thumbnail.is_empty() {
                                if let Ok(resp) = client.get(&mi.thumbnail).send().await {
                                    if resp.status().is_success() {
                                        if let Ok(bytes) = resp.bytes().await {
                                            let arc: Arc<[u8]> = bytes.to_vec().into();
                                            if let Ok(mut t) = thumbs.lock() {
                                                t.insert(mi.thumbnail.clone(), arc);
                                            }
                                        }
                                    }
                                }
                            }
                            Ok(mi)
                        }
                        Err(e) => Err(e.to_string()),
                    };

                    if let Ok(mut cs) = cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.url == url) {
                            match &result {
                                Ok(mi) => {
                                    card.title = mi.title.clone();
                                    card.thumbnail = mi.thumbnail.clone();
                                    card.duration = mi.duration;
                                    card.uploader = mi.uploader.clone();
                                    card.selected = mi.formats.first().map(|f| f.id.clone());
                                    card.formats = mi.formats.clone();
                                    card.state = CardState::Ready;
                                }
                                Err(e) => {
                                    card.state = CardState::InfoError(e.clone());
                                }
                            }
                        }
                    }
                    result.is_ok()
                }
            });
            let mut jobs = jobs.buffer_unordered(FETCH_CONCURRENCY);
            while let Some(ok) = jobs.next().await {
                if ok {
                    ok_count += 1;
                } else {
                    failed += 1;
                }
            }

            // 5. Xong: cho phép bấm "Lấy thông tin" lại.
            fetching.store(false, Ordering::Relaxed);
            if failed == 0 {
                notice.set(format!("Đã lấy thông tin {ok_count} video"), false);
            } else {
                notice.set(
                    format!("Đã lấy thông tin {ok_count} video, {failed} video lỗi"),
                    failed > 0 && ok_count == 0,
                );
            }
        });
    }

    // ------------------------------------------------------------------
    // Tải về
    // ------------------------------------------------------------------

    fn start_download(&mut self, url: &str, title: &str, format_id: Option<String>) {
        let job_id = self
            .manager
            .start(url.to_string(), title.to_string(), self.mode, format_id);
        if let Ok(mut cards) = self.cards.lock() {
            if let Some(card) = cards.iter_mut().find(|c| c.url == url) {
                card.job = Some(job_id);
            }
        }
    }

    /// Tải tất cả các thẻ đã sẵn sàng và được tick.
    fn download_all(&mut self) {
        let ready: Vec<(String, String, Option<String>)> = {
            let Ok(cards) = self.cards.lock() else {
                return;
            };
            cards
                .iter()
                .filter(|c| c.state == CardState::Ready && c.job.is_none() && c.chosen)
                .map(|c| (c.url.clone(), c.title.clone(), c.selected.clone()))
                .collect()
        };
        for (url, title, format_id) in ready {
            self.start_download(&url, &title, format_id);
        }
    }

    /// Tải một khoảng trong danh sách, ví dụ "2-5" (đánh số từ 1).
    fn download_range(&mut self) {
        let count = self.cards.lock().map(|c| c.len()).unwrap_or(0);
        let Some((start, end)) = parse_range(&self.range_input, count) else {
            self.notice.set(
                "Phạm vi không hợp lệ — ví dụ: 2-5 (đánh số từ 1)",
                true,
            );
            return;
        };
        let ready: Vec<(String, String, Option<String>)> = {
            let Ok(cards) = self.cards.lock() else {
                return;
            };
            cards
                .iter()
                .skip(start)
                .take(end - start)
                .filter(|c| c.state == CardState::Ready && c.job.is_none())
                .map(|c| (c.url.clone(), c.title.clone(), c.selected.clone()))
                .collect()
        };
        for (url, title, format_id) in ready {
            self.start_download(&url, &title, format_id);
        }
    }

    fn set_all_chosen(&mut self, chosen: bool) {
        if let Ok(mut cards) = self.cards.lock() {
            for card in cards.iter_mut() {
                card.chosen = chosen;
            }
        }
    }

    // ------------------------------------------------------------------
    // Vẽ giao diện
    // ------------------------------------------------------------------

    fn top_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        egui::Panel::top("top")
            // Đường kẻ dưới header dùng màu viền tường minh thay vì đen đậm.
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show(ui, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    // Logo: ô vuông bo góc màu nhấn với mũi tên tải xuống.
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

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("Tải video")
                                .size(18.0)
                                .bold_font()
                                .color(pal.fg),
                        );
                        ui.label(
                            RichText::new("yt-dlp · hỗ trợ 1000+ nguồn")
                                .size(SIZE_SECONDARY)
                                .color(pal.muted),
                        );
                    });

                    // Nhóm bên phải: dùng bố cục căn phải của egui nên không cần
                    // tính khoảng trống bằng số cố định.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, color) = {
                            let tools = self.tools.lock().unwrap();
                            match &tools.ytdlp_status {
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
                                ToolStatus::Missing => ("yt-dlp: chưa có".to_string(), pal.error),
                                ToolStatus::Failed(e) => (format!("yt-dlp: {e}"), pal.error),
                                ToolStatus::Unknown => ("yt-dlp: …".to_string(), pal.muted),
                            }
                        };

                        let gear = egui::Button::new(
                            RichText::new("⚙  Cài đặt")
                                .color(if self.show_settings { pal.accent } else { pal.fg }),
                        )
                        .fill(pal.card_bg)
                        .stroke(Stroke::new(
                            1.0,
                            if self.show_settings { pal.accent } else { pal.border },
                        ));
                        if ui.add(gear).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        // Chấm trạng thái + nhãn phiên bản yt-dlp.
                        ui.label(RichText::new(label).size(SIZE_SECONDARY).color(color));
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                    });
                });
                ui.add_space(2.0);
            });
    }

    /// Thanh trạng thái phía dưới: số phiên tải và thư mục lưu.
    fn bottom_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        let (mut waiting, mut active, mut done, mut failed) = (0usize, 0usize, 0usize, 0usize);
        let total = {
            let cards = self.cards.lock().map(|c| c.clone()).unwrap_or_default();
            for card in &cards {
                if let Some(job) = card.job.as_ref().and_then(|id| self.manager.find(id)) {
                    match job.status {
                        JobStatus::Queued => waiting += 1,
                        JobStatus::Downloading | JobStatus::Merging => active += 1,
                        JobStatus::Done => done += 1,
                        JobStatus::Error => failed += 1,
                        JobStatus::Cancelled => {}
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
                        "{total} video · {active} đang tải · {waiting} chờ · {done} xong{}",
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

    fn central_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).fill(pal.bg))
            .show(ui, |ui| {
                // Cột nội dung giới hạn 760px và được đặt vào giữa vùng khả dụng.
                //
                // Vị trí cột được tính tay (không dùng add_space trong hàng ngang)
                // vì add_space sẽ làm chiều cao khả dụng của hàng ngang bị co về 0.
                let full = ui.max_rect();
                let width = full.width().min(MAX_CONTENT_WIDTH);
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
                self.input_area(&mut column, &pal);
                column.add_space(8.0);
                self.card_list(&mut column, &pal);
            });
    }

    /// Ô nhập URL + hàng nút MP4/MP3/Lấy thông tin.
    fn input_area(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        // Ctrl+Enter chạy lấy thông tin. Phải bắt trước khi vẽ ô nhập để
        // event không bị TextEdit nuốt (ô nhập nhiều dòng nên Enter chỉ xuống dòng).
        let ctrl_enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
        if ctrl_enter {
            self.pending_fetch = true;
        }

        const URL_EDIT_SALT: &str = "url_input_edit";
        let mut edit_state_id = egui::Id::NULL;
        let mut edit_rect = egui::Rect::ZERO;
        let mut fetch_clicked = false;

        ui.horizontal(|ui| {
            // Ô nhập URL.
            //
            // egui-winit đổi Ctrl+C/X/V thành Event::Copy/Cut/Paste rồi bỏ
            // luôn Event::Key, nên ta để egui tự xử lý: copy/cắt/dán trong
            // ô nhập và copy phần text đã bôi đen ở các label khác của app.
            //
            // Id của TextEdit lấy thẳng từ response để chắc chắn trùng với
            // id mà egui dùng lưu TextEditState — dùng để biết vùng đang bôi
            // đen khi Dán/Chép/Cắt/Chọn tất cả.
            let btn_w = 62.0;
            // Cột nút Dán/Xoá chỉ rộng một nút (trước đây trừ hai lần nên ô nhập
            // bị chừa khoảng trống thừa bên phải).
            let edit_w = (ui.available_width() - btn_w - ui.spacing().item_spacing.x).max(240.0);
            let (edit_out, _) = egui::TextEdit::multiline(&mut self.url_input)
                .id_salt(URL_EDIT_SALT)
                .hint_text("Dán một hoặc nhiều URL (ngăn cách bằng dấu phẩy hoặc xuống dòng)")
                .desired_width(edit_w)
                .desired_rows(3)
                .show_returning_text(ui);
            edit_state_id = edit_out.response.id;
            edit_rect = edit_out.response.rect;

            // Nút phụ: Dán / Xoá.
            ui.vertical(|ui| {
                if ui
                    .add_sized([btn_w, 28.0], egui::Button::new("Dán"))
                    .clicked()
                {
                    if let Some(text) = clipboard::get_text() {
                        clipboard::paste(&mut self.url_input, &edit_state_id, ui.ctx(), &text);
                        edit_out.response.request_focus();
                        self.pending_fetch = true;
                    }
                }
                if ui
                    .add_sized([btn_w, 28.0], egui::Button::new("Xoá"))
                    .clicked()
                {
                    self.url_input.clear();
                    self.last_url_input.clear();
                    edit_out.response.request_focus();
                }
            });
        });

        self.url_context_menu(ui, edit_state_id, edit_rect);

        // Tự lấy thông tin khi dán link: phát hiện phần vừa thêm vào có dạng URL.
        if self.url_input != self.last_url_input {
            let added = if self.url_input.starts_with(&self.last_url_input) {
                self.url_input[self.last_url_input.len()..].to_string()
            } else if self.last_url_input.starts_with(&self.url_input) {
                String::new()
            } else {
                self.url_input.clone()
            };
            self.last_url_input = self.url_input.clone();
            // Chỉ coi là "dán" khi phần thêm vào đủ dài và có dạng URL — tránh
            // bắt khi người dùng gõ tay từng ký tự.
            if added.len() >= 8 && added.contains("://") {
                self.pending_fetch = true;
            }
        }

        // Hàng nút: MP4 / MP3 / Lấy thông tin.
        ui.horizontal(|ui| {
            // Nút chọn định dạng dạng "segmented": hai nút sát nhau.
            let video = self.mode == FormatMode::Video;
            let video_btn = egui::Button::new(
                RichText::new("▶  Video MP4")
                    .bold_font()
                    .color(if video { Color32::WHITE } else { pal.muted }),
            )
            .fill(if video { pal.accent } else { pal.card_bg })
            .stroke(Stroke::new(1.0, if video { pal.accent } else { pal.border }))
            .min_size(Vec2::new(116.0, 34.0));

            let audio = self.mode == FormatMode::Audio;
            let audio_btn = egui::Button::new(
                RichText::new("♪  Âm thanh MP3")
                    .bold_font()
                    .color(if audio { Color32::WHITE } else { pal.muted }),
            )
            .fill(if audio { pal.accent } else { pal.card_bg })
            .stroke(Stroke::new(1.0, if audio { pal.accent } else { pal.border }))
            .min_size(Vec2::new(136.0, 34.0));

            let old_spacing = ui.spacing().item_spacing.x;
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.add(video_btn).clicked() {
                self.mode = FormatMode::Video;
            }
            if ui.add(audio_btn).clicked() {
                self.mode = FormatMode::Audio;
            }
            ui.spacing_mut().item_spacing.x = old_spacing;

            ui.add_space(8.0);
            let fetching = self.fetching.load(Ordering::Relaxed);
            // Nhãn "Đang lấy…" để không nhầm với đang tải video.
            let button = egui::Button::new(
                RichText::new(if fetching { "Đang lấy…" } else { "Lấy thông tin" })
                    .color(Color32::WHITE)
                    .bold_font(),
            )
            .fill(if fetching { pal.muted } else { pal.accent })
            .min_size(Vec2::new(140.0, 34.0));
            if ui.add(button).clicked() {
                fetch_clicked = true;
            }

            if fetching {
                ui.spinner();
            }
        });

        ui.label(
            RichText::new("Hỗ trợ playlist YouTube (URL có list=…) · Ctrl+Enter để lấy thông tin")
                .size(SIZE_SECONDARY)
                .color(pal.muted),
        );

        // Thông báo dạng "pill" có nền nhạt, dễ nhìn hơn dòng chữ trơn.
        if let Some((text, is_error)) = self.notice.get() {
            let (fg, bg) = if is_error {
                (pal.error, pal.error_soft)
            } else {
                (pal.success, pal.success_soft)
            };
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
                            if ui.small_button("✕").clicked() {
                                self.notice.clear();
                            }
                        });
                    });
                });
        }

        if fetch_clicked || self.pending_fetch {
            self.pending_fetch = false;
            self.fetch_all();
        }
    }

    /// Menu ngữ cảnh của ô nhập URL.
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

        // Menu ngữ cảnh: Dán / Chép / Cắt / Chọn tất cả / Xoá hết.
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

        // Ctrl+A: bôi đen toàn bộ (egui không tự xử lý phím này).
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::A)) {
            clipboard::select_all(&self.url_input, &edit_state_id, ui.ctx());
        }
    }

    /// Danh sách thẻ video (nằm trong cột nội dung đã căn giữa).
    fn card_list(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let cards: Vec<Card> = self.cards.lock().map(|c| c.clone()).unwrap_or_default();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if cards.is_empty() {
                    self.empty_state(ui, pal);
                    return;
                }

                let show_checkbox = cards.len() > 1;
                let mut actions = CardActions::default();

                for (idx, card) in cards.iter().enumerate() {
                    self.render_card(ui, idx, card, show_checkbox, pal, &mut actions);
                }

                // Thanh công cụ danh sách — chỉ hiện khi có nhiều hơn một video.
                if cards.len() > 1 {
                    let chosen_count = cards.iter().filter(|c| c.chosen).count();
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(pal.card_bg)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Đã chọn {chosen_count}/{}",
                                        cards.len()
                                    ))
                                    .bold_font()
                                    .size(SIZE_SECONDARY)
                                    .color(pal.fg),
                                );
                                if ui.small_button("Chọn tất cả").clicked() {
                                    self.set_all_chosen(true);
                                }
                                if ui.small_button("Bỏ chọn").clicked() {
                                    self.set_all_chosen(false);
                                }
                                if ui.small_button("Xoá danh sách").clicked() {
                                    self.clear_idle_cards();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Tải theo phạm vi")
                                        .size(SIZE_SECONDARY)
                                        .color(pal.muted),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.range_input)
                                        .desired_width(70.0)
                                        .hint_text("2-5"),
                                );
                                if ui.button("Tải phạm vi").clicked() {
                                    self.download_range();
                                }
                            });
                        });
                }

                let ready_count = cards
                    .iter()
                    .filter(|c| c.state == CardState::Ready && c.job.is_none() && c.chosen)
                    .count();
                if ready_count > 1 {
                    ui.add_space(6.0);
                    let button = egui::Button::new(
                        RichText::new(format!("⬇  Tải tất cả ({ready_count})"))
                            .color(Color32::WHITE)
                            .bold_font(),
                    )
                    .fill(pal.accent);
                    // Độ rộng vô hạn trong min_size làm vỡ bố cục — dùng add_sized.
                    if ui.add_sized([ui.available_width(), 38.0], button).clicked() {
                        self.download_all();
                    }
                }
                ui.add_space(8.0);

                // Áp dụng hành động sau khi vẽ xong (tránh khoá lồng nhau).
                if let Some((idx, format_id)) = actions.select {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.get_mut(idx) {
                            card.selected = Some(format_id);
                        }
                    }
                }
                if let Some(idx) = actions.remove {
                    self.remove_card(idx);
                }
                if let Some(url) = actions.retry_fetch {
                    // Bỏ thẻ lỗi rồi lấy thông tin lại từ đầu.
                    if let Ok(mut cs) = self.cards.lock() {
                        cs.retain(|c| c.url != url);
                    }
                    self.fetch_urls(vec![url]);
                }
                if let Some(idx) = actions.toggle_chosen {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.get_mut(idx) {
                            card.chosen = !card.chosen;
                        }
                    }
                }
                if let Some((url, title, format_id)) = actions.start {
                    self.start_download(&url, &title, format_id);
                }
                if let Some(job_id) = actions.cancel {
                    self.manager.cancel(&job_id);
                }
                if let Some(path) = actions.reveal {
                    paths::reveal_in_file_manager(&path);
                }
                if let Some((src, name)) = actions.save_as {
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_file_name(&name)
                        .set_directory(src.parent().unwrap_or(&self.output_dir))
                        .save_file()
                    {
                        if let Err(e) = crate::download::copy_to(&src, &dest) {
                            self.notice.set(e.to_string(), true);
                        } else {
                            self.notice
                                .set(format!("Đã lưu: {}", dest.display()), false);
                        }
                    }
                }
            });
    }

    /// Màn hình trống: hướng dẫn 3 bước + các trang hỗ trợ.
    fn empty_state(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            // Biểu tượng lớn trong vòng tròn nhạt.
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
            ui.label(RichText::new("Chưa có video nào").size(17.0).bold_font().color(pal.fg));
            ui.add_space(12.0);

            let steps = [
                ("1", "Dán link video hoặc playlist vào ô phía trên"),
                ("2", "Chọn MP4 (video) hoặc MP3 (âm thanh), rồi bấm “Lấy thông tin”"),
                ("3", "Chọn chất lượng rồi bấm “Tải”"),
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
                    ui.spinner();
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
        idx: usize,
        card: &Card,
        show_checkbox: bool,
        pal: &Palette,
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
            // Đổ bóng nhẹ cho thẻ để có chiều sâu.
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
                        if ui.checkbox(&mut chosen, "").changed() {
                            actions.toggle_chosen = Some(idx);
                        }
                        ui.add_space(4.0);
                    }

                    // Ảnh thumbnail.
                    let thumb_key = card.thumbnail.clone();
                    let bytes = self
                        .thumbs
                        .lock()
                        .ok()
                        .and_then(|t| t.get(&thumb_key).cloned());
                    match bytes {
                        Some(bytes) => {
                            let uri = format!("bytes://thumb_{}", stable_hash(&thumb_key));
                            let image = egui::Image::from_bytes(uri, bytes)
                                .fit_to_exact_size(THUMB_SIZE)
                                .corner_radius(6.0);
                            ui.add(image);
                        }
                        None => {
                            // Khung placeholder phải đúng kích thước thumbnail.
                            // Dùng `Frame` ở đây sẽ bị co giãn theo bề ngang còn
                            // trống của `ui.horizontal`, đẩy cột chữ bên phải về
                            // ~0 px và làm chữ vỡ từng ký tự.
                            let (rect, _) =
                                ui.allocate_exact_size(THUMB_SIZE, egui::Sense::hover());
                            ui.painter().rect_filled(rect, 6.0, pal.bg);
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

                        match &card.state {
                            CardState::Loading => {
                                ui.label(
                                    RichText::new("Đang lấy thông tin…")
                                        .color(pal.muted)
                                        .size(SIZE_SECONDARY),
                                );
                            }
                            CardState::InfoError(err) => {
                                ui.label(
                                    RichText::new("Không lấy được video").color(pal.error).bold_font(),
                                );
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
                                ui.horizontal(|ui| {
                                    if ui.small_button("Thử lại").clicked() {
                                        actions.retry_fetch = Some(card.url.clone());
                                    }
                                    if ui.small_button("Bỏ khỏi danh sách").clicked() {
                                        actions.remove = Some(idx);
                                    }
                                });
                            }
                            CardState::Ready => {
                                let title = if card.title.is_empty() {
                                    "Không tên"
                                } else {
                                    card.title.as_str()
                                };
                                // Hàng tiêu đề: tên video + nút xoá thẻ ở góc phải.
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Min),
                                        |ui| {
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text("Xoá khỏi danh sách")
                                                .clicked()
                                            {
                                                actions.remove = Some(idx);
                                            }
                                            ui.with_layout(
                                                egui::Layout::left_to_right(egui::Align::Min),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(title)
                                                                .color(pal.fg)
                                                                .bold_font()
                                                                .size(14.0),
                                                        )
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        },
                                    );
                                });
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
                                    if let Some(picked) = chip_flow(ui, &items, pal) {
                                        actions.select =
                                            Some((idx, card.formats[picked].id.clone()));
                                    }
                                }

                                ui.add_space(6.0);
                                self.render_job_area(ui, card, pal, actions);
                            }
                        }
                    });
                });
            });

        ui.add_space(6.0);
    }

    /// Khu vực trạng thái tải của một thẻ (thanh tiến trình + nút).
    fn render_job_area(
        &mut self,
        ui: &mut egui::Ui,
        card: &Card,
        pal: &Palette,
        actions: &mut CardActions,
    ) {
        let Some(job_id) = card.job.clone() else {
            // Chưa tải: nút hành động chính (màu cam).
            let label = match self.mode {
                FormatMode::Video => "⬇  Tải video MP4",
                FormatMode::Audio => "⬇  Tải âm thanh MP3",
            };
            let button = egui::Button::new(
                RichText::new(label).color(Color32::WHITE).bold_font(),
            )
            .fill(pal.accent)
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

        let Some(job) = self.manager.find(&job_id) else {
            ui.label(
                RichText::new("Đang chuẩn bị…")
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
            );
            return;
        };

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
                            if ui.small_button("Mở thư mục").clicked() {
                                if let Some(p) = &job.path {
                                    actions.reveal = Some(p.clone());
                                }
                            }
                            if ui.small_button("Lưu thành…").clicked() {
                                if let Some(p) = &job.path {
                                    actions.save_as = Some((
                                        p.clone(),
                                        job.filename.clone().unwrap_or_default(),
                                    ));
                                }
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
                if ui.small_button("Thử lại").clicked() {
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
                    if ui.small_button("Tải lại").clicked() {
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
                let pct = (job.percent / 100.0).clamp(0.0, 1.0);
                let mut bar = egui::ProgressBar::new(pct)
                    .fill(pal.accent)
                    .desired_height(16.0)
                    .show_percentage();
                if job.total == 0 {
                    bar = bar.animate(true);
                }
                ui.add(bar);

                ui.horizontal(|ui| {
                    ui.label(RichText::new(status_line(&job)).color(pal.muted).size(SIZE_SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Hủy").clicked() {
                            actions.cancel = Some(job_id.clone());
                        }
                    });
                });
            }
        }
    }

    // ------------------------------------------------------------------
    // Panel Cài đặt
    // ------------------------------------------------------------------

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        // Bọc trong vùng cuộn dọc để nội dung không bị cắt khi cửa sổ thấp.
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Cài đặt").size(16.0).bold_font().color(pal.fg));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            self.show_settings = false;
                        }
                    });
                });
                ui.add_space(10.0);

                let mut changed = false;

                // --- Thư mục lưu ---
                ui.label(RichText::new("Thư mục lưu video").bold_font().color(pal.fg));
                path_line(ui, &self.output_dir, &pal);
                ui.horizontal(|ui| {
                    if ui.button("Chọn thư mục…").clicked() {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_directory(&self.output_dir)
                            .pick_folder()
                        {
                            self.output_dir = dir;
                            self.settings.set_output_dir(self.output_dir.clone());
                            let _ = self.settings.save();
                            let manager = Arc::clone(&self.manager);
                            let output_dir = self.output_dir.clone();
                            let ytdlp = self
                                .tools
                                .lock()
                                .ok()
                                .and_then(|t| t.ytdlp_path.clone())
                                .unwrap_or_else(ytdlp::managed_path);
                            let ffmpeg = self.tools.lock().ok().and_then(|t| t.ffmpeg_path.clone());
                            manager.set_config(ToolConfig {
                                ytdlp,
                                ffmpeg,
                                output_dir,
                            });
                        }
                    }
                    if ui.button("Mở").clicked() {
                        paths::open_dir(&self.output_dir);
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // --- yt-dlp ---
                ui.label(RichText::new("yt-dlp").bold_font().color(pal.fg));
                let ytdlp_state = {
                    let tools = self.tools.lock().unwrap();
                    let (text, color) = match &tools.ytdlp_status {
                        ToolStatus::Ready => (
                            format!(
                                "Đã cài — phiên bản {}",
                                tools.ytdlp_version.clone().unwrap_or_else(|| "?".into())
                            ),
                            pal.success,
                        ),
                        ToolStatus::Working(done, total) => (
                            format!(
                                "Đang tải bản mới… {} / {}",
                                format_bytes(*done as f64),
                                format_bytes(*total as f64)
                            ),
                            pal.accent,
                        ),
                        ToolStatus::Missing => ("Chưa cài — hãy tải bản mới nhất".into(), pal.error),
                        ToolStatus::Failed(e) => (format!("Lỗi: {e}"), pal.error),
                        ToolStatus::Unknown => ("Đang kiểm tra…".into(), pal.muted),
                    };
                    ui.label(RichText::new(text).color(color).size(SIZE_SECONDARY));
                    if let Some(p) = &tools.ytdlp_path {
                        path_line(ui, p, &pal);
                    }
                    tools.ytdlp_status.clone()
                };
                ui.horizontal(|ui| {
                    let busy = matches!(ytdlp_state, ToolStatus::Working(_, _));
                    // Cam chỉ dùng khi thật sự cần hành động (thiếu/lỗi).
                    let primary = matches!(
                        ytdlp_state,
                        ToolStatus::Missing | ToolStatus::Failed(_)
                    );
                    let button = egui::Button::new(
                        RichText::new(if busy {
                            "Đang cập nhật…"
                        } else {
                            "Cập nhật yt-dlp"
                        })
                        .color(if primary { Color32::WHITE } else { pal.fg }),
                    )
                    .fill(if primary { pal.accent } else { pal.card_bg })
                    .stroke(Stroke::new(1.0, if primary { pal.accent } else { pal.border }));
                    if ui.add(button).clicked() && !busy {
                        self.update_ytdlp();
                    }
                    if ui.button("Chọn file…").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_file_name(ytdlp::binary_name())
                            .pick_file()
                        {
                            self.settings.ytdlp_path = Some(p.to_string_lossy().to_string());
                            let _ = self.settings.save();
                            self.resolve_tools();
                        }
                    }
                });
                let source = self
                    .tools
                    .lock()
                    .ok()
                    .and_then(|t| t.ytdlp_path.clone())
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!(
                        "Nguồn: {} · cập nhật từ release mới nhất của {}",
                        ytdlp::source_label(&source),
                        ytdlp::repo_label()
                    ))
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
                );

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // --- ffmpeg ---
                ui.label(RichText::new("ffmpeg").bold_font().color(pal.fg));
                let ffmpeg_state = {
                    let tools = self.tools.lock().unwrap();
                    let (text, color) = match &tools.ffmpeg_status {
                        ToolStatus::Ready => {
                            let ver = tools
                                .ffmpeg_version
                                .clone()
                                .map(|v| format!("Đã cài — phiên bản {v}"))
                                .unwrap_or_else(|| "Đã cài".to_string());
                            (ver, pal.success)
                        }
                        ToolStatus::Working(done, total) => (
                            format!(
                                "Đang tải… {} / {}",
                                format_bytes(*done as f64),
                                format_bytes(*total as f64)
                            ),
                            pal.accent,
                        ),
                        ToolStatus::Missing => (
                            "Chưa cài — cần cho ghép video và MP3".into(),
                            pal.error,
                        ),
                        ToolStatus::Failed(e) => (format!("Lỗi: {e}"), pal.error),
                        ToolStatus::Unknown => ("Đang kiểm tra…".into(), pal.muted),
                    };
                    ui.label(RichText::new(text).color(color).size(SIZE_SECONDARY));
                    if let Some(p) = &tools.ffmpeg_path {
                        path_line(ui, p, &pal);
                    }
                    tools.ffmpeg_status.clone()
                };
                let busy_ffmpeg = matches!(ffmpeg_state, ToolStatus::Working(_, _));
                let ffmpeg_installed = matches!(ffmpeg_state, ToolStatus::Ready);
                let ffmpeg_primary = !ffmpeg_installed
                    || matches!(ffmpeg_state, ToolStatus::Failed(_));
                let button = egui::Button::new(
                    RichText::new(if busy_ffmpeg {
                        "Đang tải…"
                    } else if ffmpeg_installed {
                        "Cập nhật ffmpeg"
                    } else {
                        "Tải ffmpeg"
                    })
                    .color(if ffmpeg_primary { Color32::WHITE } else { pal.fg }),
                )
                .fill(if ffmpeg_primary { pal.accent } else { pal.card_bg })
                .stroke(Stroke::new(
                    1.0,
                    if ffmpeg_primary { pal.accent } else { pal.border },
                ));
                if ui.add(button).clicked() && !busy_ffmpeg {
                    self.install_ffmpeg();
                }
                ui.label(
                    RichText::new(format!(
                        "Bản tải cho Windows khoảng {} MB — chỉ cần khi ghép video hoặc chuyển MP3.",
                        ffmpeg::WINDOWS_BUILD_SIZE_MB
                    ))
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
                );

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // --- Chất lượng MP3 ---
                ui.label(RichText::new("Chất lượng MP3").bold_font().color(pal.fg));
                let current_quality = self.settings.mp3_quality;
                let mut new_quality = None;
                egui::ComboBox::from_id_salt("mp3_quality")
                    .selected_text(current_quality.label())
                    .show_ui(ui, |ui| {
                        for q in Mp3Quality::all() {
                            if ui
                                .selectable_label(q == current_quality, q.label())
                                .clicked()
                            {
                                new_quality = Some(q);
                            }
                        }
                    });
                if let Some(q) = new_quality {
                    self.settings.mp3_quality = q;
                    changed = true;
                }
                ui.label(
                    RichText::new("Áp dụng khi chọn chế độ MP3.")
                        .color(pal.muted)
                        .size(SIZE_SECONDARY),
                );

                ui.add_space(10.0);

                // --- Cookie từ trình duyệt ---
                ui.label(RichText::new("Cookie từ trình duyệt").bold_font().color(pal.fg));
                let current_cookie = self.settings.cookie_source;
                let mut new_cookie = None;
                egui::ComboBox::from_id_salt("cookie_source")
                    .selected_text(current_cookie.label())
                    .show_ui(ui, |ui| {
                        for c in CookieSource::all() {
                            if ui
                                .selectable_label(c == current_cookie, c.label())
                                .clicked()
                            {
                                new_cookie = Some(c);
                            }
                        }
                    });
                if let Some(c) = new_cookie {
                    self.settings.cookie_source = c;
                    changed = true;
                }
                ui.label(
                    RichText::new("Dùng cookie đăng nhập của trình duyệt để xem video cần đăng nhập.")
                        .color(pal.muted)
                        .size(SIZE_SECONDARY),
                );

                ui.add_space(10.0);

                // --- Giao diện ---
                ui.label(RichText::new("Giao diện").bold_font().color(pal.fg));
                let current_theme = self.theme;
                let mut new_theme = None;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(current_theme.label())
                    .show_ui(ui, |ui| {
                        for t in ThemeMode::all() {
                            if ui.selectable_label(t == current_theme, t.label()).clicked() {
                                new_theme = Some(t);
                            }
                        }
                    });
                if let Some(t) = new_theme {
                    self.set_theme(t, ui.ctx().clone());
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                // --- Tuỳ chọn tải xuống ---
                ui.label(RichText::new("Tuỳ chọn tải xuống").bold_font().color(pal.fg));

                ui.label(
                    RichText::new("Mẫu tên file")
                        .color(pal.fg)
                        .size(SIZE_SECONDARY),
                );
                let mut template = self
                    .settings
                    .filename_template
                    .clone()
                    .unwrap_or_else(|| crate::download::DEFAULT_FILENAME_TEMPLATE.to_string());
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut template)
                            .desired_width(f32::INFINITY)
                            .hint_text(crate::download::DEFAULT_FILENAME_TEMPLATE),
                    )
                    .changed()
                {
                    self.settings.filename_template = Some(template.clone());
                    changed = true;
                }
                ui.label(
                    RichText::new(
                        "Có thể dùng: %(title)s, %(uploader)s, %(id)s, %(ext)s — \
                         mặc định cắt tiêu đề 100 byte và thêm id để không trùng tên",
                    )
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
                );

                ui.add_space(6.0);
                ui.label(RichText::new("Proxy").color(pal.fg).size(SIZE_SECONDARY));
                let mut proxy = self.settings.proxy.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut proxy)
                            .desired_width(f32::INFINITY)
                            .hint_text("socks5://127.0.0.1:1080"),
                    )
                    .changed()
                {
                    self.settings.proxy = Some(proxy.clone());
                    changed = true;
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new("Giới hạn tốc độ").color(pal.fg).size(SIZE_SECONDARY),
                );
                let mut rate = self.settings.rate_limit.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut rate)
                            .desired_width(f32::INFINITY)
                            .hint_text("2M"),
                    )
                    .changed()
                {
                    self.settings.rate_limit = Some(rate.clone());
                    changed = true;
                }

                ui.add_space(6.0);
                let mut embed_subs = self.settings.embed_subtitles;
                if ui
                    .checkbox(&mut embed_subs, "Nhúng phụ đề vào file (cần ffmpeg)")
                    .changed()
                {
                    self.settings.embed_subtitles = embed_subs;
                    changed = true;
                }
                let mut embed_thumb = self.settings.embed_thumbnail;
                if ui
                    .checkbox(&mut embed_thumb, "Nhúng ảnh thumbnail vào file (cần ffmpeg)")
                    .changed()
                {
                    self.settings.embed_thumbnail = embed_thumb;
                    changed = true;
                }

                if changed {
                    let _ = self.settings.save();
                    self.apply_download_options();
                }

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
                        RichText::new(format!(
                            "Công cụ: {}",
                            paths::tools_dir().display()
                        ))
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
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Yêu cầu vẽ lại định kỳ để tiến trình tải và ảnh thumbnail tự cập nhật.
        ui.ctx().request_repaint_after(REPAINT_INTERVAL);

        // Esc đóng panel Cài đặt.
        if self.show_settings
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.show_settings = false;
        }

        self.top_panel(ui);
        self.bottom_panel(ui);

        if self.show_settings {
            egui::Panel::right("settings")
                .exact_size(320.0)
                .frame(egui::Frame::side_top_panel(ui.style()).fill(self.palette().card_bg))
                .show(ui, |ui| self.side_panel(ui));
        }

        self.central_panel(ui);
    }
}

// ----------------------------------------------------------------------
// Tiện ích vẽ
// ----------------------------------------------------------------------

/// Kiểu chung cho cả hai chế độ sáng/tối.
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
    // Bo góc đồng nhất cho nút, ô nhập, combo box.
    let radius = egui::CornerRadius::same(8);
    style.visuals.widgets.noninteractive.corner_radius = radius;
    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.widgets.hovered.corner_radius = radius;
    style.visuals.widgets.active.corner_radius = radius;
    style.visuals.widgets.open.corner_radius = radius;

    // Cỡ chữ rõ ràng cho từng kiểu văn bản.
    use egui::{FontFamily, FontId, TextStyle};
    style.text_styles.insert(TextStyle::Heading, FontId::new(20.0, bold_family()));
    style.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));
    style.visuals.hyperlink_color = pal.accent;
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
    // Cho phép bôi đen rồi copy (Ctrl+C) mọi chữ hiển thị trong app.
    style.interaction.selectable_labels = true;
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

/// Vẽ một hàng chip tự xuống dòng khi hẹp, trả về chỉ số chip được bấm.
fn chip_flow(ui: &mut egui::Ui, items: &[(String, bool)], pal: &Palette) -> Option<usize> {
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
        let color = if *selected {
            pal.chip_selected_fg
        } else {
            pal.chip_fg
        };
        let galley = ui.painter().layout_no_wrap(label.clone(), font.clone(), color);
        let size = galley.size() + pad * 2.0;

        // Tự xuống dòng khi không còn đủ chỗ.
        if x > 0.0 && x + size.x > avail {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }

        let rect = egui::Rect::from_min_size(origin + egui::vec2(x, y), size);
        let response =
            ui.interact(rect, ui.scope_id().with(("quality_chip", i)), egui::Sense::click());
        if response.clicked() {
            clicked = Some(i);
        }
        if ui.is_rect_visible(rect) {
            let bg = if *selected {
                pal.chip_selected_bg
            } else {
                pal.chip_bg
            };
            let border = if *selected {
                pal.chip_selected_border
            } else {
                pal.chip_border
            };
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
fn status_line(job: &crate::download::Job) -> String {
    let mut parts: Vec<String> = Vec::new();
    let phase = match job.status {
        crate::download::JobStatus::Downloading => job.stream_label(),
        other => other.label(),
    };
    parts.push(phase.to_string());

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

/// Định dạng thời gian còn lại.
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

fn set_ytdlp_status(tools: &Arc<Mutex<ToolState>>, status: ToolStatus) {
    if let Ok(mut t) = tools.lock() {
        t.ytdlp_status = status;
    }
}

/// Mở rộng playlist (tối đa 3 lệnh cùng lúc).
async fn expand_playlists(
    ytdlp: &std::path::Path,
    urls: &[String],
    cookies: CookieSource,
) -> Vec<(String, Vec<String>)> {
    // Chuyển sang danh sách sở hữu trước khi tạo future để future không
    // mượn lifetime của iterator.
    let playlist_urls: Vec<String> = urls
        .iter()
        .filter(|u| u.contains("list="))
        .cloned()
        .collect();

    let requests = playlist_urls.into_iter().map(|url| {
        let ytdlp = ytdlp.to_path_buf();
        async move {
            let entries = info::fetch_playlist(&ytdlp, &url, cookies)
                .await
                .unwrap_or_default();
            (url, entries)
        }
    });

    let mut out = Vec::new();
    let mut stream = stream::iter(requests).buffer_unordered(3);
    while let Some(item) = stream.next().await {
        out.push(item);
    }
    out
}

/// Tách danh sách URL từ nội dung ô nhập, bỏ trùng lặp.
fn parse_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(|c: char| c.is_whitespace() || c == ',') {
        let t = part.trim();
        if t.starts_with("http") && !out.iter().any(|u| u == t) {
            out.push(t.to_string());
        }
    }
    out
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
    let start = a.min(len);
    let end = b.min(len);
    if start == 0 {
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
    fn parse_urls_splits_on_whitespace_and_comma() {
        let urls = parse_urls("https://a.com/x, https://b.com/y\nhttps://c.com/z");
        assert_eq!(urls.len(), 3);
        assert!(urls[0].starts_with("https://a.com"));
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
    fn parse_urls_ignores_empty_input() {
        assert!(parse_urls("").is_empty());
        assert!(parse_urls("   \n ").is_empty());
    }
}