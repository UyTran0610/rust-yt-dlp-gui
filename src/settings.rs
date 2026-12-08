//! Cấu hình người dùng, lưu dạng JSON trong thư mục dữ liệu của app.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::paths;

/// Chất lượng âm thanh khi chuyển sang MP3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mp3Quality {
    /// Chất lượng tốt nhất mà nguồn cung cấp (mặc định).
    #[default]
    #[serde(rename = "best")]
    Best,
    /// 320 kbps.
    #[serde(rename = "320")]
    High320,
    /// 192 kbps.
    #[serde(rename = "192")]
    Mid192,
    /// 128 kbps.
    #[serde(rename = "128")]
    Low128,
}

impl Mp3Quality {
    pub fn label(self) -> &'static str {
        match self {
            Mp3Quality::Best => "Tốt nhất",
            Mp3Quality::High320 => "320 kbps",
            Mp3Quality::Mid192 => "192 kbps",
            Mp3Quality::Low128 => "128 kbps",
        }
    }

    /// Giá trị cho tham số `--audio-quality` của yt-dlp (0 = tốt nhất).
    pub fn audio_quality(self) -> &'static str {
        match self {
            Mp3Quality::Best => "0",
            Mp3Quality::High320 => "320K",
            Mp3Quality::Mid192 => "192K",
            Mp3Quality::Low128 => "128K",
        }
    }

    /// Danh sách lựa chọn (dùng cho ComboBox).
    pub fn all() -> [Mp3Quality; 4] {
        [
            Mp3Quality::Best,
            Mp3Quality::High320,
            Mp3Quality::Mid192,
            Mp3Quality::Low128,
        ]
    }
}

/// Định dạng file âm thanh ở chế độ chỉ tải âm thanh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    /// MP3 — mã hoá lại qua ffmpeg (mặc định, phổ thông nhất).
    #[default]
    Mp3,
    /// M4A (AAC) — nhẹ hơn MP3 cùng chất lượng.
    M4a,
    /// Opus — nén tốt nhất trong các định dạng có mã hoá.
    Opus,
    /// FLAC — không tổn hao, dung lượng lớn.
    Flac,
    /// WAV — không nén.
    Wav,
    /// Giữ nguyên luồng âm thanh gốc: không mã hoá lại, không cần ffmpeg.
    Original,
}

impl AudioFormat {
    pub fn label(self) -> &'static str {
        match self {
            AudioFormat::Mp3 => "MP3 (phổ biến nhất)",
            AudioFormat::M4a => "M4A (AAC)",
            AudioFormat::Opus => "Opus",
            AudioFormat::Flac => "FLAC (không tổn hao)",
            AudioFormat::Wav => "WAV (không nén)",
            AudioFormat::Original => "Giữ nguyên bản gốc",
        }
    }

    /// Định dạng truyền cho `--audio-format`; `None` = giữ nguyên bản gốc.
    pub fn yt_dlp_format(self) -> Option<&'static str> {
        match self {
            AudioFormat::Mp3 => Some("mp3"),
            AudioFormat::M4a => Some("m4a"),
            AudioFormat::Opus => Some("opus"),
            AudioFormat::Flac => Some("flac"),
            AudioFormat::Wav => Some("wav"),
            AudioFormat::Original => None,
        }
    }

    /// Nhãn ngắn để hiện trên nút gạt (MP4 | M4A).
    pub fn short_label(self) -> &'static str {
        match self {
            AudioFormat::Mp3 => "MP3",
            AudioFormat::M4a => "M4A",
            AudioFormat::Opus => "Opus",
            AudioFormat::Flac => "FLAC",
            AudioFormat::Wav => "WAV",
            AudioFormat::Original => "Gốc",
        }
    }

    /// Có cần ffmpeg để chuyển đổi không.
    pub fn needs_ffmpeg(self) -> bool {
        self.yt_dlp_format().is_some()
    }

    pub fn all() -> [AudioFormat; 6] {
        [
            AudioFormat::Mp3,
            AudioFormat::M4a,
            AudioFormat::Opus,
            AudioFormat::Flac,
            AudioFormat::Wav,
            AudioFormat::Original,
        ]
    }
}

/// Mức ưu tiên codec video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    /// Chất lượng cao nhất — có thể là AV1/VP9, một số thiết bị không mở được.
    #[default]
    Best,
    /// Ưu tiên H.264 + AAC để mở được trên iPhone, Smart TV, Premiere…
    Compatible,
}

impl VideoCodec {
    pub fn label(self) -> &'static str {
        match self {
            VideoCodec::Best => "Chất lượng cao nhất",
            VideoCodec::Compatible => "Ưu tiên tương thích (H.264)",
        }
    }

    /// Chỉ giữ lại các định dạng video khớp codec (dùng cho danh sách chất lượng).
    pub fn vcodec_prefix(self) -> Option<&'static str> {
        match self {
            VideoCodec::Best => None,
            VideoCodec::Compatible => Some("avc"),
        }
    }

    /// Bộ chọn luồng âm thanh.
    pub fn audio_selector(self) -> &'static str {
        match self {
            VideoCodec::Best => "bestaudio",
            VideoCodec::Compatible => "bestaudio[acodec^=mp4a]/bestaudio",
        }
    }

    pub fn all() -> [VideoCodec; 2] {
        [VideoCodec::Best, VideoCodec::Compatible]
    }
}

/// Cách xử lý khi URL trỏ tới một playlist (kênh, album, trang cá nhân…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PlaylistMode {
    /// Tự động: URL có mã video (`watch?v=…`) → tải đúng video đó; URL kênh /
    /// playlist → bung toàn bộ danh sách (mặc định).
    #[default]
    Auto,
    /// Luôn bung playlist/kênh, kể cả URL `watch?v=…&list=…`.
    Full,
    /// Không bao giờ bung — mỗi URL là một video.
    Single,
}

impl PlaylistMode {
    pub fn label(self) -> &'static str {
        match self {
            PlaylistMode::Auto => "Tự động theo link",
            PlaylistMode::Full => "Tải cả playlist/kênh",
            PlaylistMode::Single => "Chỉ một video",
        }
    }

    pub fn all() -> [PlaylistMode; 3] {
        [
            PlaylistMode::Auto,
            PlaylistMode::Full,
            PlaylistMode::Single,
        ]
    }
}

/// JS runtime dùng cho yt-dlp (cần cho YouTube từ bản yt-dlp 2025.11.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum JsRuntimeChoice {
    /// Tự dò theo thứ tự ưu tiên của yt-dlp: Deno → Node → QuickJS → Bun.
    #[default]
    Auto,
    /// Chỉ dùng Deno.
    Deno,
    /// Chỉ dùng Node.js.
    Node,
    /// Không dùng JS runtime nào.
    None,
}

impl JsRuntimeChoice {
    pub fn label(self) -> &'static str {
        match self {
            JsRuntimeChoice::Auto => "Tự động (khuyên dùng)",
            JsRuntimeChoice::Deno => "Deno",
            JsRuntimeChoice::Node => "Node.js",
            JsRuntimeChoice::None => "Không dùng",
        }
    }

    pub fn all() -> [JsRuntimeChoice; 4] {
        [
            JsRuntimeChoice::Auto,
            JsRuntimeChoice::Deno,
            JsRuntimeChoice::Node,
            JsRuntimeChoice::None,
        ]
    }
}

/// Kênh cập nhật của yt-dlp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    /// Bản phát hành chính thức (ra khoảng 1 tháng 1 lần).
    #[default]
    Stable,
    /// Bản dựng hằng đêm từ master — vá lỗi trong ngày khi YouTube đổi thuật toán.
    Nightly,
}

impl UpdateChannel {
    pub fn label(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "Ổn định (khuyên dùng)",
            UpdateChannel::Nightly => "Thử nghiệm (cập nhật hằng ngày)",
        }
    }

    pub fn all() -> [UpdateChannel; 2] {
        [UpdateChannel::Stable, UpdateChannel::Nightly]
    }
}

/// Nguồn cookie lấy từ trình duyệt (dùng để vượt lỗi "cần đăng nhập").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CookieSource {
    /// Không dùng cookie.
    #[default]
    None,
    Firefox,
    Chrome,
    Edge,
    Chromium,
    Brave,
    Opera,
    Vivaldi,
}

impl CookieSource {
    pub fn label(self) -> &'static str {
        match self {
            CookieSource::None => "Không",
            CookieSource::Firefox => "Firefox",
            CookieSource::Chrome => "Chrome",
            CookieSource::Edge => "Edge",
            CookieSource::Chromium => "Chromium",
            CookieSource::Brave => "Brave",
            CookieSource::Opera => "Opera",
            CookieSource::Vivaldi => "Vivaldi",
        }
    }

    /// Tên trình duyệt truyền cho `--cookies-from-browser` của yt-dlp.
    pub fn browser(self) -> Option<&'static str> {
        match self {
            CookieSource::None => None,
            CookieSource::Firefox => Some("firefox"),
            CookieSource::Chrome => Some("chrome"),
            CookieSource::Edge => Some("edge"),
            CookieSource::Chromium => Some("chromium"),
            CookieSource::Brave => Some("brave"),
            CookieSource::Opera => Some("opera"),
            CookieSource::Vivaldi => Some("vivaldi"),
        }
    }

    pub fn all() -> [CookieSource; 8] {
        [
            CookieSource::None,
            CookieSource::Firefox,
            CookieSource::Chrome,
            CookieSource::Edge,
            CookieSource::Chromium,
            CookieSource::Brave,
            CookieSource::Opera,
            CookieSource::Vivaldi,
        ]
    }
}

/// Giao diện sáng/tối.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
    /// Theo chế độ sáng/tối của hệ điều hành.
    System,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Sáng",
            ThemeMode::Dark => "Tối",
            ThemeMode::System => "Theo hệ thống",
        }
    }

    pub fn all() -> [ThemeMode; 3] {
        [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System]
    }
}

/// Cỡ giao diện (phóng to/thu nhỏ toàn bộ chữ và nút).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiScale {
    #[serde(rename = "90")]
    Small,
    #[default]
    #[serde(rename = "100")]
    Normal,
    #[serde(rename = "110")]
    Large,
    #[serde(rename = "125")]
    Larger,
    #[serde(rename = "150")]
    Largest,
}

impl UiScale {
    pub fn label(self) -> &'static str {
        match self {
            UiScale::Small => "Nhỏ (90%)",
            UiScale::Normal => "Bình thường (100%)",
            UiScale::Large => "Lớn (110%)",
            UiScale::Larger => "Rất lớn (125%)",
            UiScale::Largest => "Cực lớn (150%)",
        }
    }

    /// Hệ số phóng to truyền cho `egui::Context::set_zoom_factor`.
    pub fn zoom_factor(self) -> f32 {
        match self {
            UiScale::Small => 0.9,
            UiScale::Normal => 1.0,
            UiScale::Large => 1.1,
            UiScale::Larger => 1.25,
            UiScale::Largest => 1.5,
        }
    }

    pub fn all() -> [UiScale; 5] {
        [
            UiScale::Small,
            UiScale::Normal,
            UiScale::Large,
            UiScale::Larger,
            UiScale::Largest,
        ]
    }
}

/// Cấu hình người dùng.
///
/// Mọi trường mới đều có `#[serde(default)]` để file `settings.json` cũ
/// (không có các trường này) vẫn đọc được bình thường.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    /// Thư mục lưu file tải về.
    #[serde(default)]
    pub output_dir: Option<String>,
    /// Đường dẫn tuyệt đối tới yt-dlp do người dùng chỉ định (ghi đè bản app quản lý).
    #[serde(default)]
    pub ytdlp_path: Option<String>,
    /// Đường dẫn tới ffmpeg do người dùng chỉ định.
    #[serde(default)]
    pub ffmpeg_path: Option<String>,
    /// Chất lượng MP3 (mặc định: tốt nhất).
    #[serde(default)]
    pub mp3_quality: Mp3Quality,
    /// Định dạng file âm thanh (mặc định: MP3).
    #[serde(default)]
    pub audio_format: AudioFormat,
    /// Mức ưu tiên codec video (mặc định: chất lượng cao nhất).
    #[serde(default)]
    pub video_codec: VideoCodec,
    /// Trình duyệt lấy cookie (mặc định: không dùng).
    #[serde(default)]
    pub cookie_source: CookieSource,
    /// Đường dẫn tới file `cookies.txt` (dùng thay cho cookie trình duyệt).
    #[serde(default)]
    pub cookies_file: Option<String>,
    /// Giao diện sáng/tối.
    #[serde(default)]
    pub theme: ThemeMode,
    /// Giảm hiệu ứng chuyển động: tắt mọi hiệu ứng trượt/mờ dần và vòng xoay chờ.
    #[serde(default)]
    pub reduce_motion: bool,
    /// Cỡ giao diện.
    #[serde(default)]
    pub ui_scale: UiScale,
    /// Ẩn panel "Đã tải" bên trái (mặc định: hiện).
    #[serde(default)]
    pub hide_history: bool,
    /// Mẫu tên file của yt-dlp, ví dụ `%(uploader)s - %(title)s.%(ext)s`.
    #[serde(default)]
    pub filename_template: Option<String>,
    /// Proxy, ví dụ `socks5://127.0.0.1:1080`.
    #[serde(default)]
    pub proxy: Option<String>,
    /// Giới hạn tốc độ, ví dụ `2M`.
    #[serde(default)]
    pub rate_limit: Option<String>,
    /// Nhúng phụ đề vào file khi tải.
    #[serde(default)]
    pub embed_subtitles: bool,
    /// Tải phụ đề thành file rời (`.srt`) bên cạnh video.
    #[serde(default)]
    pub subtitle_separate: bool,
    /// Lấy cả phụ đề tự động (auto-generated) của YouTube.
    #[serde(default)]
    pub subtitle_auto: bool,
    /// Ngôn ngữ phụ đề, ví dụ `vi,en.*`.
    #[serde(default)]
    pub subtitle_langs: Option<String>,
    /// Định dạng chuyển đổi phụ đề, ví dụ `srt`.
    #[serde(default)]
    pub convert_subs: Option<String>,
    /// Nhúng ảnh thumbnail vào file khi tải.
    #[serde(default)]
    pub embed_thumbnail: bool,
    /// Nhúng metadata (tên, ca sĩ, album…) vào file.
    #[serde(default)]
    pub embed_metadata: bool,
    /// Giữ lại danh sách chapter trong file.
    #[serde(default)]
    pub embed_chapters: bool,
    /// Cắt bỏ / đánh dấu đoạn quảng cáo SponsorBlock.
    #[serde(default)]
    pub sponsorblock: SponsorBlockMode,
    /// Các loại đoạn SponsorBlock, ví dụ `sponsor,intro`.
    #[serde(default)]
    pub sponsorblock_categories: Option<String>,
    /// Tách video thành nhiều file theo chapter.
    #[serde(default)]
    pub split_chapters: bool,
    /// Chỉ tải một đoạn, ví dụ `*01:20-03:45`.
    #[serde(default)]
    pub download_sections: Option<String>,
    /// Số luồng tải song song cho video chia mảnh (0 = mặc định của yt-dlp).
    #[serde(default)]
    pub concurrent_fragments: u32,
    /// Ghi nhớ video đã tải và bỏ qua khi tải lại cùng playlist.
    #[serde(default)]
    pub download_archive: bool,
    /// Tải livestream từ đầu buổi phát.
    #[serde(default)]
    pub live_from_start: bool,
    /// Chờ tới khi livestream/premiere mở màn.
    #[serde(default)]
    pub wait_for_video: bool,
    /// Nghỉ giữa các video khi tải playlist, ví dụ `5-10`.
    #[serde(default)]
    pub sleep_interval: Option<String>,
    /// Bộ lọc video, ví dụ `!is_live` hoặc `duration > 60`.
    #[serde(default)]
    pub match_filters: Option<String>,
    /// Cách xử lý URL playlist/kênh.
    #[serde(default)]
    pub playlist_mode: PlaylistMode,
    /// JS runtime dùng cho yt-dlp.
    #[serde(default)]
    pub js_runtime: JsRuntimeChoice,
    /// Kênh cập nhật yt-dlp.
    #[serde(default)]
    pub update_channel: UpdateChannel,
}

/// Chế độ xử lý đoạn quảng cáo SponsorBlock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SponsorBlockMode {
    /// Không dùng.
    #[default]
    Off,
    /// Cắt bỏ hẳn đoạn quảng cáo khỏi video (cần ffmpeg).
    Remove,
    /// Đánh dấu thành chapter thay vì cắt (cần ffmpeg).
    Mark,
}

impl SponsorBlockMode {
    pub fn label(self) -> &'static str {
        match self {
            SponsorBlockMode::Off => "Không xử lý",
            SponsorBlockMode::Remove => "Cắt bỏ đoạn quảng cáo",
            SponsorBlockMode::Mark => "Đánh dấu thành chapter",
        }
    }

    pub fn all() -> [SponsorBlockMode; 3] {
        [
            SponsorBlockMode::Off,
            SponsorBlockMode::Remove,
            SponsorBlockMode::Mark,
        ]
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::load_from(&paths::settings_file())
    }

    fn load_from(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str(&text) {
            Ok(settings) => settings,
            Err(_) => {
                // Giữ file hỏng làm .bak thay vì âm thầm xoá mọi cài đặt.
                let _ = std::fs::rename(path, path.with_extension("json.bak"));
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        paths::ensure_dirs()?;
        self.save_to(&paths::settings_file())
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn output_dir(&self) -> PathBuf {
        self.output_dir
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(paths::default_output_dir)
    }

    pub fn set_output_dir(&mut self, dir: PathBuf) {
        self.output_dir = Some(dir.to_string_lossy().to_string());
    }

    /// Chuỗi đã cắt khoảng trắng, `None` nếu rỗng.
    pub fn trimmed(value: &Option<String>) -> Option<String> {
        value
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    /// Danh sách ngôn ngữ phụ đề hiện dùng (mặc định `vi,en.*`).
    pub fn effective_subtitle_langs(&self) -> Option<String> {
        match Self::trimmed(&self.subtitle_langs) {
            Some(v) => Some(v),
            None if self.embed_subtitles || self.subtitle_separate => {
                Some(DEFAULT_SUBTITLE_LANGS.to_string())
            }
            None => None,
        }
    }
}

/// Ngôn ngữ phụ đề mặc định khi bật tuỳ chọn phụ đề.
pub const DEFAULT_SUBTITLE_LANGS: &str = "vi,en.*";

/// Danh sách loại SponsorBlock mặc định.
pub const DEFAULT_SPONSORBLOCK_CATEGORIES: &str = "sponsor";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_file_still_loads() {
        // File settings.json cũ không có các trường mới → phải đọc được bình thường.
        let old = r#"{
            "output_dir": "C:/Downloads",
            "mp3_quality": "320",
            "cookie_source": "firefox",
            "theme": "dark",
            "embed_subtitles": true
        }"#;
        let s: Settings = serde_json::from_str(old).expect("không đọc được settings cũ");
        assert_eq!(s.output_dir.as_deref(), Some("C:/Downloads"));
        assert_eq!(s.mp3_quality, Mp3Quality::High320);
        assert_eq!(s.cookie_source, CookieSource::Firefox);
        assert_eq!(s.theme, ThemeMode::Dark);
        assert!(s.embed_subtitles);
        // Các trường mới lấy giá trị mặc định.
        assert_eq!(s.audio_format, AudioFormat::Mp3);
        assert_eq!(s.video_codec, VideoCodec::Best);
        assert_eq!(s.playlist_mode, PlaylistMode::Auto);
        assert_eq!(s.js_runtime, JsRuntimeChoice::Auto);
        assert_eq!(s.update_channel, UpdateChannel::Stable);
        assert!(!s.reduce_motion);
        assert_eq!(s.ui_scale, UiScale::Normal);
        assert!(!s.hide_history);
    }

    #[test]
    fn general_settings_round_trip() {
        let s = Settings {
            theme: ThemeMode::System,
            reduce_motion: true,
            ui_scale: UiScale::Larger,
            ..Default::default()
        };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"system\""), "{text}");
        assert!(text.contains("\"125\""), "{text}");
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back.theme, ThemeMode::System);
        assert!(back.reduce_motion);
        assert_eq!(back.ui_scale, UiScale::Larger);
        assert_eq!(back.ui_scale.zoom_factor(), 1.25);
    }

    #[test]
    fn audio_format_maps_to_yt_dlp_flag() {
        assert_eq!(AudioFormat::Mp3.yt_dlp_format(), Some("mp3"));
        assert_eq!(AudioFormat::M4a.yt_dlp_format(), Some("m4a"));
        assert_eq!(AudioFormat::Original.yt_dlp_format(), None);
        assert!(!AudioFormat::Original.needs_ffmpeg());
        assert!(AudioFormat::Flac.needs_ffmpeg());
    }

    #[test]
    fn subtitle_langs_fall_back_to_default_when_enabled() {
        let mut s = Settings::default();
        assert!(s.effective_subtitle_langs().is_none());
        s.embed_subtitles = true;
        assert_eq!(
            s.effective_subtitle_langs().as_deref(),
            Some(DEFAULT_SUBTITLE_LANGS)
        );
        s.subtitle_langs = Some("  fr  ".into());
        assert_eq!(s.effective_subtitle_langs().as_deref(), Some("fr"));
    }

    #[test]
    fn corrupt_settings_are_kept_as_bak() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{ hỏng").unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.theme, ThemeMode::default());
        assert!(dir.join("settings.json.bak").is_file());
        assert!(!path.exists());
        loaded.save_to(&path).unwrap();
        assert!(path.is_file());
        assert!(!dir.join("settings.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cookie_source_supports_more_browsers() {
        assert_eq!(CookieSource::Brave.browser(), Some("brave"));
        assert_eq!(CookieSource::Vivaldi.browser(), Some("vivaldi"));
        assert_eq!(CookieSource::Opera.browser(), Some("opera"));
        assert_eq!(CookieSource::None.browser(), None);
    }
}