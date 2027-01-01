//! Cấu hình người dùng, lưu dạng JSON trong thư mục dữ liệu của app.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::i18n::Lang;
use crate::paths;

/// Chất lượng âm thanh khi chuyển sang MP3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mp3Quality {
    /// Chất lượng tốt nhất mà nguồn cung cấp (mặc định).
    #[default]
    #[serde(rename = "best")]
    Best,
    #[serde(rename = "320")]
    High320,
    #[serde(rename = "192")]
    Mid192,
    #[serde(rename = "128")]
    Low128,
}

impl Mp3Quality {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Mp3Quality::Best => match lang {
                Lang::Vi => "Tốt nhất",
                Lang::En => "Best",
            },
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

    pub fn all() -> [Mp3Quality; 4] {
        [
            Mp3Quality::Best,
            Mp3Quality::High320,
            Mp3Quality::Mid192,
            Mp3Quality::Low128,
        ]
    }
}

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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            AudioFormat::Mp3 => match lang {
                Lang::Vi => "MP3 (phổ biến nhất)",
                Lang::En => "MP3 (most common)",
            },
            AudioFormat::M4a => "M4A (AAC)",
            AudioFormat::Opus => "Opus",
            AudioFormat::Flac => match lang {
                Lang::Vi => "FLAC (không tổn hao)",
                Lang::En => "FLAC (lossless)",
            },
            AudioFormat::Wav => match lang {
                Lang::Vi => "WAV (không nén)",
                Lang::En => "WAV (uncompressed)",
            },
            AudioFormat::Original => match lang {
                Lang::Vi => "Giữ nguyên bản gốc",
                Lang::En => "Keep original",
            },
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

    pub fn short_label(self, lang: Lang) -> &'static str {
        match self {
            AudioFormat::Mp3 => "MP3",
            AudioFormat::M4a => "M4A",
            AudioFormat::Opus => "Opus",
            AudioFormat::Flac => "FLAC",
            AudioFormat::Wav => "WAV",
            AudioFormat::Original => match lang {
                Lang::Vi => "Gốc",
                Lang::En => "Original",
            },
        }
    }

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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            VideoCodec::Best => match lang {
                Lang::Vi => "Chất lượng cao nhất",
                Lang::En => "Highest quality",
            },
            VideoCodec::Compatible => match lang {
                Lang::Vi => "Ưu tiên tương thích (H.264)",
                Lang::En => "Compatibility first (H.264)",
            },
        }
    }

    /// Chỉ giữ lại các định dạng video khớp codec (dùng cho danh sách chất lượng).
    pub fn vcodec_prefix(self) -> Option<&'static str> {
        match self {
            VideoCodec::Best => None,
            VideoCodec::Compatible => Some("avc"),
        }
    }

    /// Bộ lọc video khi chưa có `format_id` cụ thể.
    pub fn video_selector(self) -> &'static str {
        match self {
            VideoCodec::Best => "bestvideo",
            VideoCodec::Compatible => "bestvideo[vcodec^=avc]",
        }
    }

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

/// Container khi ghép video + âm thanh (`--merge-output-format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VideoContainer {
    /// MP4 — phổ biến nhất, mặc định như trước đây.
    #[default]
    Mp4,
    /// MKV giữ AV1/VP9 + Opus nguyên bản, tránh remux MP4 kém tương thích.
    Mkv,
    Webm,
}

impl VideoContainer {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            VideoContainer::Mp4 => match lang {
                Lang::Vi => "MP4 (phổ biến nhất)",
                Lang::En => "MP4 (most common)",
            },
            VideoContainer::Mkv => "MKV",
            VideoContainer::Webm => "WebM",
        }
    }

    pub fn yt_dlp_format(self) -> &'static str {
        match self {
            VideoContainer::Mp4 => "mp4",
            VideoContainer::Mkv => "mkv",
            VideoContainer::Webm => "webm",
        }
    }

    pub fn all() -> [VideoContainer; 3] {
        [VideoContainer::Mp4, VideoContainer::Mkv, VideoContainer::Webm]
    }
}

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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            PlaylistMode::Auto => match lang {
                Lang::Vi => "Tự động theo link",
                Lang::En => "Auto by link",
            },
            PlaylistMode::Full => match lang {
                Lang::Vi => "Tải cả playlist/kênh",
                Lang::En => "Download whole playlist/channel",
            },
            PlaylistMode::Single => match lang {
                Lang::Vi => "Chỉ một video",
                Lang::En => "Single video only",
            },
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
    Deno,
    Node,
    None,
}

impl JsRuntimeChoice {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            JsRuntimeChoice::Auto => match lang {
                Lang::Vi => "Tự động (khuyên dùng)",
                Lang::En => "Auto (recommended)",
            },
            JsRuntimeChoice::Deno => "Deno",
            JsRuntimeChoice::Node => "Node.js",
            JsRuntimeChoice::None => match lang {
                Lang::Vi => "Không dùng",
                Lang::En => "Don't use",
            },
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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            UpdateChannel::Stable => match lang {
                Lang::Vi => "Ổn định (khuyên dùng)",
                Lang::En => "Stable (recommended)",
            },
            UpdateChannel::Nightly => match lang {
                Lang::Vi => "Thử nghiệm (cập nhật hằng ngày)",
                Lang::En => "Nightly (updated daily)",
            },
        }
    }

    pub fn all() -> [UpdateChannel; 2] {
        [UpdateChannel::Stable, UpdateChannel::Nightly]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CookieSource {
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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            CookieSource::None => match lang {
                Lang::Vi => "Không",
                Lang::En => "None",
            },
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
    System,
}

impl ThemeMode {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            ThemeMode::Light => match lang {
                Lang::Vi => "Sáng",
                Lang::En => "Light",
            },
            ThemeMode::Dark => match lang {
                Lang::Vi => "Tối",
                Lang::En => "Dark",
            },
            ThemeMode::System => match lang {
                Lang::Vi => "Theo hệ thống",
                Lang::En => "System",
            },
        }
    }

    pub fn all() -> [ThemeMode; 3] {
        [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System]
    }
}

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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            UiScale::Small => match lang {
                Lang::Vi => "Nhỏ (90%)",
                Lang::En => "Small (90%)",
            },
            UiScale::Normal => match lang {
                Lang::Vi => "Bình thường (100%)",
                Lang::En => "Normal (100%)",
            },
            UiScale::Large => match lang {
                Lang::Vi => "Lớn (110%)",
                Lang::En => "Large (110%)",
            },
            UiScale::Larger => match lang {
                Lang::Vi => "Rất lớn (125%)",
                Lang::En => "Very large (125%)",
            },
            UiScale::Largest => match lang {
                Lang::Vi => "Cực lớn (150%)",
                Lang::En => "Largest (150%)",
            },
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
    #[serde(default)]
    pub output_dir: Option<String>,
    /// Ghi đè bản yt-dlp do app quản lý.
    #[serde(default)]
    pub ytdlp_path: Option<String>,
    #[serde(default)]
    pub ffmpeg_path: Option<String>,
    #[serde(default)]
    pub mp3_quality: Mp3Quality,
    #[serde(default)]
    pub audio_format: AudioFormat,
    #[serde(default)]
    pub video_codec: VideoCodec,
    #[serde(default)]
    pub video_container: VideoContainer,
    #[serde(default)]
    pub cookie_source: CookieSource,
    /// Dùng thay cho cookie trình duyệt (file `cookies.txt` thắng).
    #[serde(default)]
    pub cookies_file: Option<String>,
    #[serde(default)]
    pub theme: ThemeMode,
    /// Giảm hiệu ứng chuyển động: tắt mọi hiệu ứng trượt/mờ dần và vòng xoay chờ.
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default)]
    pub ui_scale: UiScale,
    #[serde(default)]
    pub language: Lang,
    /// Ẩn panel "Đã tải" bên trái.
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
    #[serde(default)]
    pub embed_thumbnail: bool,
    /// Nhúng metadata (tên, ca sĩ, album…) vào file.
    #[serde(default)]
    pub embed_metadata: bool,
    /// Giữ lại danh sách chapter trong file.
    #[serde(default)]
    pub embed_chapters: bool,
    #[serde(default)]
    pub sponsorblock: SponsorBlockMode,
    /// Các loại đoạn SponsorBlock, ví dụ `sponsor,intro`.
    #[serde(default)]
    pub sponsorblock_categories: Option<String>,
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
    /// Bộ lọc video, ví dụ `!is_live` hoặc `duration > 60`.
    #[serde(default)]
    pub match_filters: Option<String>,
    /// Tham số yt-dlp bổ sung dùng chung dò + tải, ví dụ `--impersonate chrome`.
    #[serde(default)]
    pub extra_ytdlp_args: Option<String>,
    #[serde(default)]
    pub playlist_mode: PlaylistMode,
    /// Số video lấy từ playlist trong một đợt dò; `None` = mặc định 500.
    /// `Option` để `Settings::default()` (derive) không thành 0.
    #[serde(default)]
    pub playlist_video_limit: Option<usize>,
    #[serde(default)]
    pub js_runtime: JsRuntimeChoice,
    #[serde(default)]
    pub update_channel: UpdateChannel,
    /// Kênh của bản yt-dlp do app quản lý đang cài trên đĩa. Thiếu (None) với
    /// bản cũ: suy từ dạng tag (nightly có 4 phần). Đổi kênh mà không có
    /// trường này thì so số phiên bản sẽ tưởng bản cũ vẫn mới.
    #[serde(default)]
    pub installed_ytdlp_channel: Option<UpdateChannel>,
    /// Mốc (giây epoch) lần tự kiểm tra yt-dlp gần nhất — throttle việc hỏi GitHub mỗi lần mở app.
    #[serde(default)]
    pub last_update_check_at: u64,
    /// Trường lạ do bản mới hơn ghi (bản này chưa biết tên): giữ nguyên khi
    /// lưu lại để hạ cấp rồi nâng cấp không mất cài đặt mới.
    #[serde(default, flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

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
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            SponsorBlockMode::Off => match lang {
                Lang::Vi => "Không xử lý",
                Lang::En => "Off",
            },
            SponsorBlockMode::Remove => match lang {
                Lang::Vi => "Cắt bỏ đoạn tài trợ",
                Lang::En => "Remove sponsor segments",
            },
            SponsorBlockMode::Mark => match lang {
                Lang::Vi => "Đánh dấu thành chương",
                Lang::En => "Mark as chapters",
            },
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

/// Số video lấy từ playlist mặc định khi chưa đặt (trần cũ trước đây).
pub const DEFAULT_PLAYLIST_VIDEO_LIMIT: usize = 500;
/// Trần trên của số video mỗi đợt; đợt splice còn kẹp theo trần tổng số
/// thẻ ở `app` để danh sách không phình vô hạn.
pub const MAX_PLAYLIST_VIDEO_LIMIT: usize = 2000;

impl Settings {
    /// Số video lấy từ playlist hiện dùng: chưa đặt thì 500, đặt ngoài
    /// khoảng thì kẹp lại (0 không được thành "không giới hạn").
    pub fn effective_playlist_video_limit(&self) -> usize {
        self.playlist_video_limit
            .unwrap_or(DEFAULT_PLAYLIST_VIDEO_LIMIT)
            .clamp(1, MAX_PLAYLIST_VIDEO_LIMIT)
    }

    /// Đọc cài đặt kèm thông báo khi phải đặt lại dữ liệu:
    /// file hỏng hẳn đã được giữ thành `.bak`, hoặc vài trường không hợp lệ
    /// (ví dụ giá trị enum của bản khác) đã lùi về mặc định.
    pub(crate) fn load_with_notice() -> Result<(Self, Option<String>)> {
        Self::load_from_report(&paths::settings_file())
    }

    /// Giống `History::load_from`: chưa có file thì mặc định, lỗi đọc thì
    /// `Err` để người gọi không ghi đè lên dữ liệu thật ở lần lưu sau.
    /// JSON hỏng từng trường không xoá sạch mọi cài đặt — chỉ trường hỏng
    /// lùi về mặc định, trường lành giữ nguyên.
    #[cfg(test)]
    fn load_from(path: &Path) -> Result<Self> {
        Ok(Self::load_from_report(path)?.0)
    }

    fn load_from_report(path: &Path) -> Result<(Self, Option<String>)> {
        let Some(text) = paths::read_json_text(path)? else {
            return Ok((Self::default(), None));
        };
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => {
                // JSON hỏng hẳn: giữ bản sao `.bak` như trước để khôi phục tay.
                std::fs::rename(path, path.with_extension("json.bak"))?;
                return Ok((
                    Self::default(),
                    Some(
                        Lang::En.settings_file_corrupt_notice(
                            path.with_extension("json.bak").display(),
                        ),
                    ),
                ));
            }
        };
        // Vòng cứu từng trường tốn O(số khoá × kích thước): file giả mạo với
        // hàng chục nghìn khoá sẽ treo lúc khởi động. Settings thật có vài
        // chục trường — vượt xa số này thì giữ `.bak` như file hỏng hẳn.
        let Some(object) = value.as_object().filter(|o| o.len() <= 1024) else {
            std::fs::rename(path, path.with_extension("json.bak"))?;
            return Ok((
                Self::default(),
                Some(
                    Lang::En.settings_file_corrupt_notice(
                        path.with_extension("json.bak").display(),
                    ),
                ),
            ));
        };
        // Thử từng trường trên bản mặc định: trường nào không parse được
        // (enum lạ, sai kiểu) thì bỏ qua, các trường còn lại vẫn giữ.
        let mut accepted = serde_json::to_value(Self::default())?
            .as_object()
            .cloned()
            .unwrap_or_default();
        let mut dropped: Vec<String> = Vec::new();
        // File cũ (trước khi có trường language) là của bản VI-only: giữ VI
        // thay vì mặc định EN của bản ghi mới.
        let legacy_no_language = !object.contains_key("language");
        for (key, field_value) in object {
            let mut trial = accepted.clone();
            trial.insert(key.clone(), field_value.clone());
            if serde_json::from_value::<Self>(serde_json::Value::Object(trial.clone())).is_ok() {
                accepted = trial;
            } else {
                dropped.push(key.clone());
            }
        }
        let mut settings: Self = serde_json::from_value(serde_json::Value::Object(accepted))?;
        if legacy_no_language {
            settings.language = Lang::Vi;
        }
        let notice = if dropped.is_empty() {
            None
        } else {
            Some(settings.language.settings_fields_reset_notice(dropped.join(", ")))
        };
        Ok((settings, notice))
    }

    pub fn save(&self) -> Result<()> {
        paths::ensure_dirs()?;
        self.save_to(&paths::settings_file())
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        // Nội dung không đổi (thoát app, rời ô nhập không sửa) thì bỏ qua
        // lượt ghi + ép đĩa: đây là chốt duy nhất, mọi nơi gọi đều hưởng lợi.
        if let Ok(Some(existing)) = paths::read_json_text(path) {
            if existing == text {
                return Ok(());
            }
        }
        paths::write_file_atomic(path, text.as_bytes())?;
        Ok(())
    }

    pub fn output_dir(&self) -> PathBuf {
        // Không kiểm tra is_dir ở đây: hàm này chạy trên luồng UI lúc mở app,
        // thư mục lưu trên ổ mạng chết sẽ treo khởi động tới timeout của OS.
        // Thư mục thiếu được tạo lại lúc tải (`create_dir_all` ở đường tải).
        self.output_dir
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(paths::default_output_dir)
    }

    pub fn set_output_dir(&mut self, dir: PathBuf) {
        self.output_dir = Some(dir.to_string_lossy().to_string());
    }

    /// Đường dẫn công cụ đã chuẩn hoá: cắt khoảng trắng và dấu ngoặc kép
    /// quanh đường dẫn (dán bằng "Copy as path" của Explorer có ngoặc kép).
    /// Mọi nơi đọc đường dẫn riêng đều dùng hàm này để không lệch nhau.
    pub fn tool_path(value: &Option<String>) -> Option<String> {
        let v = value.as_ref()?.trim().trim_matches('"').trim();
        if v.is_empty() {
            None
        } else {
            Some(v.to_string())
        }
    }

    /// Chuỗi đã cắt khoảng trắng, `None` nếu rỗng.
    pub fn trimmed(value: &Option<String>) -> Option<String> {
        value
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    /// Tham số bổ sung đã tách token và lọc cờ xung đột (xem `parse_extra_args`).
    pub fn extra_args(&self) -> Vec<String> {
        parse_extra_args(self.extra_ytdlp_args.as_deref().unwrap_or_default())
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

/// Tách ô "tham số yt-dlp bổ sung" thành token (hỗ trợ "..." và '...') và
/// bỏ cờ app đã sở hữu — output (`-o`/`--output`, `-P`/`--paths`,
/// `--progress-template`), cách chạy file (`--exec`, `-a`/`--batch-file`) và
/// in/simulate (`--print`/`-O`, `-s`/`--simulate`/`--skip-download`) — kèm
/// đúng số giá trị của cờ đó, để giá trị sót lại không thành URL lạ trước `--`.
/// Trả số token giá trị phải bỏ sau cờ bị chặn, `None` nếu cờ được giữ.
///
/// Chặn cả cờ chạy chương trình tùy ý (`--config-locations` nạp file cấu hình
/// chứa `--exec` dù có `--ignore-config`, `--netrc-cmd`, `--ffmpeg-location`,
/// `--js-runtimes`, `--downloader`/`--external-downloader` chạy chương trình
/// tải ngoài, `--plugin-dirs` nạp plugin Python) và dạng viết tắt không mơ hồ
/// của yt-dlp (`--config-loc`, `--js-runt` đều được yt-dlp chấp nhận) — khớp
/// đúng tên thôi là lọt. Cờ ngắn
/// gộp (`-xoFILE`, `-sx`) quét mọi ký tự trong cụm, không chỉ ký tự đầu.
fn blocked_extra_arg(arg: &str) -> Option<usize> {
    // (cờ dài, số token giá trị đi kèm khi không dùng dạng `=`)
    const BLOCKED_LONG: &[(&str, usize)] = &[
        ("--output", 1),
        ("--paths", 1),
        ("--exec", 1),
        ("--exec-before-download", 1),
        ("--use-postprocessor", 1),
        ("--alias", 2),
        ("--enable-file-urls", 0),
        ("--postprocessor-args", 1),
        ("--load-info-json", 1),
        ("--batch-file", 1),
        ("--print", 1),
        ("--progress-template", 1),
        ("--print-to-file", 2),
        ("--config-locations", 1),
        ("--netrc-cmd", 1),
        ("--ffmpeg-location", 1),
        ("--js-runtimes", 1),
        ("--no-js-runtimes", 0),
        ("--downloader", 1),
        ("--external-downloader", 1),
        ("--downloader-args", 1),
        ("--external-downloader-args", 1),
        ("--plugin-dirs", 1),
        ("--no-plugin-dirs", 0),
        ("--download-archive", 1),
        ("--no-download-archive", 0),
        ("--simulate", 0),
        ("--skip-download", 0),
        ("--no-download", 0),
        // Ghi đè lựa chọn playlist của app (app đặt `--no-playlist` trước extra
        // args nên `--yes-playlist` ở sau sẽ thắng) và tự cập nhật ghi đè binary.
        ("--yes-playlist", 0),
        ("--flat-playlist", 0),
        ("--no-flat-playlist", 0),
        ("--update", 0),
    ];
    // Dạng --flag=giá trị: giá trị nằm ngay trong token, trừ --print-to-file
    // còn nhận FILE ở token kế tiếp.
    let skip_for = |blocked: &str, values: usize, has_eq: bool| {
        if has_eq {
            if blocked == "--print-to-file" {
                Some(1)
            } else {
                Some(0)
            }
        } else {
            Some(values)
        }
    };
    // `--` trần (và `-`): token sau nó thành URL vị trí trong yt-dlp — bỏ
    // chính token đó, token sau vẫn là cờ như thường lệ.
    if arg == "--" || arg == "-" {
        return Some(0);
    }
    if arg.starts_with("--") {
        let (flag, has_eq) = match arg.split_once('=') {
            Some((f, _)) => (f, true),
            None => (arg, false),
        };
        for (blocked, values) in BLOCKED_LONG {
            if flag == *blocked {
                return skip_for(blocked, *values, has_eq);
            }
        }
        // Viết tắt không mơ hồ (`--config-loc`): token là tiền tố của cờ bị chặn.
        if flag.len() > 2 {
            for (blocked, values) in BLOCKED_LONG {
                if blocked.starts_with(flag) {
                    return skip_for(blocked, *values, has_eq);
                }
            }
        }
        return None;
    }
    // Cờ ngắn, kể cả gộp cụm: gặp o/O/P/a thì phần còn lại của token là giá trị
    // dính, đứng cuối cụm thì giá trị nằm ở token kế tiếp. `s` (simulate) không
    // có giá trị.
    if let Some(cluster) = arg.strip_prefix('-') {
        let chars: Vec<char> = cluster.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            match c {
                's' | 'U' => return Some(0),
                'o' | 'O' | 'P' | 'a' => {
                    return Some(if i + 1 == chars.len() { 1 } else { 0 });
                }
                _ => {}
            }
        }
    }
    None
}

pub(crate) fn parse_extra_args(text: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    // Token rỗng được trích dẫn ("") vẫn là một token: mất nó thì số giá trị
    // bị bỏ sau cờ chặn lệch sang token kế tiếp.
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            current.push(ch);
            started = true;
            escaped = false;
        } else if quote == Some('"') && ch == '\\' {
            escaped = true;
        } else if quote.is_some() {
            if Some(ch) == quote {
                quote = None;
            } else {
                current.push(ch);
            }
            started = true;
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            started = true;
        } else if ch.is_whitespace() {
            if started {
                tokens.push(std::mem::take(&mut current));
                started = false;
            }
        } else {
            current.push(ch);
            started = true;
        }
    }
    if started {
        tokens.push(current);
    }

    let mut out: Vec<String> = Vec::new();
    let mut skip_values = 0usize;
    for token in tokens {
        if skip_values > 0 {
            skip_values -= 1;
            continue;
        }
        match blocked_extra_arg(&token) {
            Some(values) => skip_values = values,
            None => out.push(token),
        }
    }
    out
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
        assert_eq!(s.language, Lang::En);
    }

    #[test]
    fn playlist_video_limit_defaults_to_500_and_clamps() {
        // Mặc định (chưa đặt) phải đúng trần cũ 500, còn giá trị sửa tay
        // ngoài khoảng phải kẹp lại thay vì thành 0 = không giới hạn.
        let mut s = Settings::default();
        assert_eq!(s.effective_playlist_video_limit(), 500);
        s.playlist_video_limit = Some(10);
        assert_eq!(s.effective_playlist_video_limit(), 10);
        s.playlist_video_limit = Some(0);
        assert_eq!(s.effective_playlist_video_limit(), 1);
        s.playlist_video_limit = Some(999_999);
        assert_eq!(s.effective_playlist_video_limit(), 2000);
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
    fn unknown_fields_survive_load_and_resave() {
        // Trường do bản mới hơn ghi: bản cũ đọc rồi lưu lại phải giữ nguyên,
        // không được âm thầm xoá rồi để lần mở lại dùng mặc định.
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-extra-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"theme":"dark","future_option":true,"future_obj":{"a":1}}"#,
        )
        .unwrap();
        let (loaded, _) = Settings::load_from_report(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::Dark);
        loaded.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"future_option\": true"), "{text}");
        assert!(text.contains("\"future_obj\""), "{text}");
        let (again, _) = Settings::load_from_report(&path).unwrap();
        assert_eq!(again.theme, ThemeMode::Dark);
        again.save_to(&path).unwrap();
        let text2 = std::fs::read_to_string(&path).unwrap();
        assert!(text2.contains("\"future_option\": true"), "{text2}");
        let _ = std::fs::remove_dir_all(&dir);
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
        let loaded = Settings::load_from(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::default());
        assert!(dir.join("settings.json.bak").is_file());
        assert!(!path.exists());
        loaded.save_to(&path).unwrap();
        assert!(path.is_file());
        assert!(!dir.join("settings.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_key_count_settings_are_kept_as_bak() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-manykeys-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut text = String::from("{");
        for i in 0..1025 {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&format!("\"k{i}\":1"));
        }
        text.push('}');
        std::fs::write(&path, text).unwrap();
        let loaded = Settings::load_from(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::default());
        assert!(dir.join("settings.json.bak").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_utf8_settings_are_kept_as_bak() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-utf8-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, [0xFF, 0xFE, 0x00]).unwrap();
        let loaded = Settings::load_from(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::default());
        assert!(dir.join("settings.json.bak").is_file());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_prefixed_settings_load_normally() {
        // PowerShell 5.1 `Set-Content -Encoding UTF8` ghi BOM: file vẫn phải
        // đọc được, không bị đổi thành .bak rồi đặt lại toàn bộ cài đặt.
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-bom-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            "\u{feff}{\"output_dir\":\"C:/MyDownloads\",\"theme\":\"dark\"}",
        )
        .unwrap();
        let loaded = Settings::load_from(&path).unwrap();
        assert_eq!(loaded.output_dir.as_deref(), Some("C:/MyDownloads"));
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert!(path.is_file(), "file còn lành phải giữ nguyên");
        assert!(!dir.join("settings.json.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_settings_file_is_error_not_default() {
        // File "cài đặt" là thư mục → đọc lỗi: phải báo Err để app không ghi đè
        // lên dữ liệu thật ở lần lưu sau, thay vì âm thầm dùng mặc định.
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-unreadable-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&path).unwrap();
        assert!(Settings::load_from(&path).is_err());
        assert!(path.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_bad_field_does_not_wipe_other_settings() {
        // Giá trị enum của bản khác / sai kiểu: chỉ trường đó lùi mặc định,
        // không đổi tên file thành .bak rồi xoá sạch mọi cài đặt.
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-field-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"output_dir":"C:/MyDownloads","theme":"dark","cookie_source":"netscape6","embed_subtitles":"yes","unknown_future_key":42}"#,
        )
        .unwrap();
        let (loaded, notice) = Settings::load_from_report(&path).unwrap();
        assert_eq!(loaded.output_dir.as_deref(), Some("C:/MyDownloads"));
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.cookie_source, CookieSource::None);
        assert!(!loaded.embed_subtitles);
        assert!(path.is_file(), "file còn lành phải giữ nguyên");
        assert!(!dir.join("settings.json.bak").exists());
        let notice = notice.expect("phải báo trường bị đặt lại");
        assert!(notice.contains("cookie_source"), "{notice}");
        assert!(notice.contains("embed_subtitles"), "{notice}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_object_settings_are_kept_as_bak() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-nonobject-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "[1,2,3]").unwrap();
        let (loaded, notice) = Settings::load_from_report(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::default());
        assert!(dir.join("settings.json.bak").is_file());
        assert!(notice.as_ref().is_some_and(|n| n.contains(".bak")), "{notice:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tool_path_strips_quotes_from_copied_paths() {
        assert_eq!(
            Settings::tool_path(&Some(r#""C:\tools\yt-dlp.exe""#.to_string())),
            Some(r"C:\tools\yt-dlp.exe".to_string())
        );
        assert_eq!(
            Settings::tool_path(&Some("  C:/tools/ffmpeg.exe  ".to_string())),
            Some("C:/tools/ffmpeg.exe".to_string())
        );
        assert_eq!(Settings::tool_path(&Some("   ".to_string())), None);
        assert_eq!(Settings::tool_path(&None), None);
    }

    #[test]
    fn invalid_language_value_falls_back_without_wiping_others() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-lang-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"theme":"dark","language":"fr"}"#,
        )
        .unwrap();
        let (loaded, notice) = Settings::load_from_report(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.language, Lang::En);
        assert!(notice.as_ref().is_some_and(|n| n.contains("language")), "{notice:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_settings_without_language_stay_vietnamese() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-lang-legacy-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"theme":"dark"}"#).unwrap();
        let (loaded, notice) = Settings::load_from_report(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert_eq!(loaded.language, Lang::Vi);
        assert!(notice.is_none(), "{notice:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enum_labels_follow_language() {
        assert_eq!(AudioFormat::Mp3.label(Lang::Vi), "MP3 (phổ biến nhất)");
        assert_eq!(AudioFormat::Mp3.label(Lang::En), "MP3 (most common)");
        assert_eq!(AudioFormat::Original.label(Lang::Vi), "Giữ nguyên bản gốc");
        assert_eq!(AudioFormat::Original.label(Lang::En), "Keep original");
        assert_eq!(AudioFormat::Flac.label(Lang::En), "FLAC (lossless)");
        assert_eq!(AudioFormat::Wav.label(Lang::En), "WAV (uncompressed)");
        assert_eq!(AudioFormat::Original.short_label(Lang::Vi), "Gốc");
        assert_eq!(AudioFormat::Original.short_label(Lang::En), "Original");
        assert_eq!(Mp3Quality::Best.label(Lang::Vi), "Tốt nhất");
        assert_eq!(Mp3Quality::Best.label(Lang::En), "Best");
        assert_eq!(VideoCodec::Best.label(Lang::En), "Highest quality");
        assert_eq!(VideoCodec::Compatible.label(Lang::Vi), "Ưu tiên tương thích (H.264)");
        assert_eq!(VideoCodec::Compatible.label(Lang::En), "Compatibility first (H.264)");
        assert_eq!(PlaylistMode::Auto.label(Lang::Vi), "Tự động theo link");
        assert_eq!(PlaylistMode::Auto.label(Lang::En), "Auto by link");
        assert_eq!(PlaylistMode::Full.label(Lang::En), "Download whole playlist/channel");
        assert_eq!(PlaylistMode::Single.label(Lang::En), "Single video only");
        assert_eq!(JsRuntimeChoice::Auto.label(Lang::En), "Auto (recommended)");
        assert_eq!(JsRuntimeChoice::None.label(Lang::Vi), "Không dùng");
        assert_eq!(JsRuntimeChoice::None.label(Lang::En), "Don't use");
        assert_eq!(UpdateChannel::Stable.label(Lang::En), "Stable (recommended)");
        assert_eq!(UpdateChannel::Nightly.label(Lang::En), "Nightly (updated daily)");
        assert_eq!(CookieSource::None.label(Lang::Vi), "Không");
        assert_eq!(CookieSource::None.label(Lang::En), "None");
        assert_eq!(ThemeMode::Light.label(Lang::En), "Light");
        assert_eq!(ThemeMode::Dark.label(Lang::Vi), "Tối");
        assert_eq!(ThemeMode::Dark.label(Lang::En), "Dark");
        assert_eq!(ThemeMode::System.label(Lang::En), "System");
        assert_eq!(UiScale::Small.label(Lang::En), "Small (90%)");
        assert_eq!(UiScale::Normal.label(Lang::Vi), "Bình thường (100%)");
        assert_eq!(UiScale::Normal.label(Lang::En), "Normal (100%)");
        assert_eq!(UiScale::Large.label(Lang::En), "Large (110%)");
        assert_eq!(UiScale::Larger.label(Lang::En), "Very large (125%)");
        assert_eq!(UiScale::Largest.label(Lang::En), "Largest (150%)");
        assert_eq!(SponsorBlockMode::Off.label(Lang::Vi), "Không xử lý");
        assert_eq!(SponsorBlockMode::Off.label(Lang::En), "Off");
        assert_eq!(SponsorBlockMode::Remove.label(Lang::En), "Remove sponsor segments");
        assert_eq!(SponsorBlockMode::Mark.label(Lang::En), "Mark as chapters");
    }

    #[test]
    fn save_to_skips_rewrite_when_content_unchanged() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-settings-dirty-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut s = Settings {
            theme: ThemeMode::Dark,
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        // Đánh mốc cũ: lưu lại cùng nội dung mà ghi đĩa thật thì mốc đổi.
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(old).unwrap();
        drop(file);
        s.save_to(&path).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            old,
            "nội dung không đổi phải bỏ qua ghi đĩa"
        );
        s.theme = ThemeMode::Light;
        s.save_to(&path).unwrap();
        assert_ne!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            old,
            "nội dung đổi thì phải ghi lại"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_container_maps_to_merge_format() {
        assert_eq!(VideoContainer::default(), VideoContainer::Mp4);
        assert_eq!(VideoContainer::Mp4.yt_dlp_format(), "mp4");
        assert_eq!(VideoContainer::Mkv.yt_dlp_format(), "mkv");
        assert_eq!(VideoContainer::Webm.yt_dlp_format(), "webm");
        assert_eq!(VideoContainer::Mkv.label(Lang::En), "MKV");
        let s: Settings = serde_json::from_str(r#"{"video_container":"webm"}"#).unwrap();
        assert_eq!(s.video_container, VideoContainer::Webm);
    }

    #[test]
    fn extra_args_parse_quotes_and_drop_conflicting_flags() {
        assert_eq!(
            parse_extra_args("--impersonate chrome --format-sort \"res,fps\" -N 4"),
            ["--impersonate", "chrome", "--format-sort", "res,fps", "-N", "4"]
        );
        // Cờ xung đột bị bỏ kèm giá trị: giá trị không sót lại thành URL.
        assert_eq!(
            parse_extra_args("-o out.mkv --paths /tmp --exec \"echo x\" -a list.txt --print '%(title)s' -s --simulate --progress-template x --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(
            parse_extra_args("--output=out.mkv --batch-file=list.txt -oFILE --geo-bypass-country US"),
            ["--geo-bypass-country", "US"]
        );
        // Alias của --print/--simulate và dạng = của --print-to-file cũng bị bỏ.
        assert_eq!(
            parse_extra_args("-O %(title)s --skip-download --no-download --print-to-file=T FILE --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        // Cờ chạy chương trình tùy ý bị chặn ở mọi dạng: đủ tên, `=`, viết tắt
        // không mơ hồ và cụm ngắn (`-xo...` = `-x` + `-o`).
        assert_eq!(
            parse_extra_args("--config-locations x.conf --netrc-cmd id --ffmpeg-location /bin/x --js-runtimes deno:/bin/x --download-archive a.txt --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(
            parse_extra_args("--config-locations=x.conf --js-runtimes=deno:/bin/x --ffmpeg-loc /bin/x --config-loc y.conf --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        // Cờ chạy chương trình tải ngoài / nạp plugin cũng bị chặn mọi dạng.
        assert_eq!(
            parse_extra_args("--downloader /bin/x --external-downloader=aria2c --downloader-args a --external-downloader-args b --plugin-dirs /tmp/p --no-plugin-dirs --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(
            parse_extra_args("-xo out.mkv -sx --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        // Cờ exec qua đường vòng (đã chứng minh chạy lệnh thật) cũng bị chặn.
        assert_eq!(
            parse_extra_args("--exec-before-download \"echo x\" --use-postprocessor Exec:exec_cmd=x --enable-file-urls --load-info-json f.json --postprocessor-args ffmpeg:-y --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(
            parse_extra_args("--alias zz --exec-before-download=y --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        // `--` trần bị bỏ: token sau nó vẫn là cờ, không thành URL lạ.
        assert_eq!(
            parse_extra_args("-- --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        // Token rỗng được trích dẫn vẫn là một token: giá trị rỗng của --exec
        // bị bỏ đúng một token, --impersonate không bị nuốt.
        assert_eq!(
            parse_extra_args("--exec \"\" --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(
            parse_extra_args("--format-sort \"\" -N 4"),
            ["--format-sort", "", "-N", "4"]
        );
        // Cờ ghi đè lựa chọn playlist của app / tự cập nhật yt-dlp bị chặn.
        assert_eq!(
            parse_extra_args("--yes-playlist --no-flat-playlist --update -U --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(
            parse_extra_args("--yes-play --upd --impersonate chrome"),
            ["--impersonate", "chrome"]
        );
        assert_eq!(parse_extra_args("  "), Vec::<String>::new());
        let s = Settings {
            extra_ytdlp_args: Some("--impersonate chrome".into()),
            ..Default::default()
        };
        assert_eq!(s.extra_args(), ["--impersonate", "chrome"]);
    }

    #[test]
    fn cookie_source_supports_more_browsers() {
        assert_eq!(CookieSource::Brave.browser(), Some("brave"));
        assert_eq!(CookieSource::Vivaldi.browser(), Some("vivaldi"));
        assert_eq!(CookieSource::Opera.browser(), Some("opera"));
        assert_eq!(CookieSource::None.browser(), None);
    }
}