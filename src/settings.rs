//! Cấu hình người dùng, lưu dạng JSON trong thư mục dữ liệu của app.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
}

impl CookieSource {
    pub fn label(self) -> &'static str {
        match self {
            CookieSource::None => "Không",
            CookieSource::Firefox => "Firefox",
            CookieSource::Chrome => "Chrome",
            CookieSource::Edge => "Edge",
        }
    }

    /// Tên trình duyệt truyền cho `--cookies-from-browser` của yt-dlp.
    pub fn browser(self) -> Option<&'static str> {
        match self {
            CookieSource::None => None,
            CookieSource::Firefox => Some("firefox"),
            CookieSource::Chrome => Some("chrome"),
            CookieSource::Edge => Some("edge"),
        }
    }

    pub fn all() -> [CookieSource; 4] {
        [
            CookieSource::None,
            CookieSource::Firefox,
            CookieSource::Chrome,
            CookieSource::Edge,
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
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Sáng",
            ThemeMode::Dark => "Tối",
        }
    }

    pub fn all() -> [ThemeMode; 2] {
        [ThemeMode::Light, ThemeMode::Dark]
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
    /// Trình duyệt lấy cookie (mặc định: không dùng).
    #[serde(default)]
    pub cookie_source: CookieSource,
    /// Giao diện sáng/tối.
    #[serde(default)]
    pub theme: ThemeMode,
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
    /// Nhúng ảnh thumbnail vào file khi tải.
    #[serde(default)]
    pub embed_thumbnail: bool,
}

impl Settings {
    pub fn load() -> Self {
        let Ok(text) = std::fs::read_to_string(paths::settings_file()) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        paths::ensure_dirs()?;
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(paths::settings_file(), text)?;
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
}
