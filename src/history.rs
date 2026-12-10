//! Lịch sử tải: các file đã tải xong (panel "Đã tải"), lưu trong `history.json`
//! cạnh `settings.json`. Khác với `download-archive.txt` của yt-dlp.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::paths;

/// Giới hạn số mục giữ lại: file và panel không phình mãi theo năm tháng.
pub const MAX_HISTORY_ITEMS: usize = 2000;

/// Một file đã tải xong.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownloadedItem {
    /// Đường dẫn file — cũng là khoá nhận diện của mục.
    pub path: PathBuf,
    pub title: String,
    /// Link nguồn, dùng để tải lại hoặc chép.
    pub url: String,
    /// URL ảnh thu nhỏ (rỗng nếu không có).
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub audio: bool,
    #[serde(default)]
    pub size_bytes: u64,
    /// Thời điểm tải xong (giây kể từ Unix epoch).
    #[serde(default)]
    pub finished_at: u64,
}

impl DownloadedItem {
    /// Tên file (không kèm thư mục).
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    /// Nhãn định dạng lấy từ đuôi file, ví dụ `MP4`.
    pub fn format_label(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default()
    }

    /// Khớp ô tìm kiếm: theo tiêu đề hoặc tên file, không phân biệt hoa thường.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            return true;
        }
        let query = query.to_lowercase();
        self.title.to_lowercase().contains(&query)
            || self.file_name().to_lowercase().contains(&query)
    }
}

/// Toàn bộ danh sách đã tải, mục mới nhất đứng đầu.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub items: Vec<DownloadedItem>,
}

impl History {
    pub fn file() -> PathBuf {
        paths::settings_file().with_file_name("history.json")
    }

    /// Đọc danh sách. Chưa có file → danh sách rỗng; file hỏng → đổi tên thành
    /// `.bak` rồi trả danh sách rỗng; lỗi đọc khác → `Err` (không được ghi đè).
    pub fn load_from(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => String::new(),
            Err(e) => return Err(e.into()),
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(mut history) => {
                history.items.truncate(MAX_HISTORY_ITEMS);
                Ok(history)
            }
            Err(_) => {
                std::fs::rename(path, path.with_extension("json.bak"))?;
                Ok(Self::default())
            }
        }
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Đọc lại file → áp thay đổi → ghi. Đọc lại trước khi ghi để hai cửa sổ
    /// app mở cùng lúc không xoá mất mục của nhau.
    ///
    /// Đọc lỗi thì không đổi bản trong bộ nhớ: lần lưu sau đọc lại file và
    /// sẽ ghi đè `self`, nên đổi ở đây chỉ tạo mục "ma" rồi biến mất.
    pub fn update(&mut self, path: &Path, change: impl FnOnce(&mut Self)) -> Result<()> {
        let mut stored = Self::load_from(path)?;
        change(&mut stored);
        stored.save_to(path)?;
        *self = stored;
        Ok(())
    }

    /// Thêm vào đầu danh sách; file trùng đường dẫn thì thay mục cũ.
    pub fn add(&mut self, item: DownloadedItem) {
        self.remove(&item.path);
        self.items.insert(0, item);
        self.items.truncate(MAX_HISTORY_ITEMS);
    }

    /// Bỏ khỏi danh sách (không đụng tới file trên máy).
    pub fn remove(&mut self, path: &Path) {
        self.items.retain(|i| i.path != path);
    }
}

pub fn age_label(now: u64, then: u64) -> String {
    let seconds = now.saturating_sub(then);
    match seconds {
        0..=59 => "vừa xong".to_string(),
        60..=3599 => format!("{} phút trước", seconds / 60),
        3600..=86_399 => format!("{} giờ trước", seconds / 3600),
        _ => format!("{} ngày trước", seconds / 86_400),
    }
}

/// Giờ hiện tại (giây kể từ Unix epoch).
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn open_file(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Bọc ngoặc kép thủ công: explorer hiểu sai đường dẫn có dấu phẩy nếu
        // không được bọc. Tên file Windows không thể chứa dấu ngoặc kép.
        let quoted = format!("\"{}\"", path.to_string_lossy().replace('/', "\\"));
        std::process::Command::new("explorer")
            .raw_arg(quoted)
            .spawn()?;
    }
    #[cfg(not(windows))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(program).arg(path).spawn()?;
        // Chờ ở luồng riêng để không để lại tiến trình zombie.
        std::thread::spawn(move || child.wait());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, title: &str) -> DownloadedItem {
        DownloadedItem {
            path: PathBuf::from(path),
            title: title.into(),
            url: "https://a.com/x".into(),
            thumbnail: String::new(),
            audio: false,
            size_bytes: 10,
            finished_at: 100,
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-history-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn newest_first_and_same_path_is_replaced() {
        let mut history = History::default();
        history.add(item("a.mp4", "A"));
        history.add(item("b.mp4", "B"));
        history.add(item("a.mp4", "A mới"));
        let titles: Vec<&str> = history.items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["A mới", "B"]);
    }

    #[test]
    fn update_keeps_entries_written_by_another_window() {
        let dir = temp_dir("merge");
        let path = dir.join("history.json");
        let (mut first, mut second) = (History::default(), History::default());
        first.update(&path, |l| l.add(item("a.mp4", "A"))).unwrap();
        second.update(&path, |l| l.add(item("b.mp4", "B"))).unwrap();
        assert_eq!(History::load_from(&path).unwrap().items.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_kept_as_bak() {
        let dir = temp_dir("corrupt");
        let path = dir.join("history.json");
        std::fs::write(&path, "{ hỏng").unwrap();
        assert!(History::load_from(&path).unwrap().items.is_empty());
        assert!(dir.join("history.json.bak").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped_at_newest_items() {
        let mut history = History::default();
        for i in 0..(MAX_HISTORY_ITEMS + 5) {
            history.add(item(&format!("f{i}.mp4"), "x"));
        }
        assert_eq!(history.items.len(), MAX_HISTORY_ITEMS);
        assert_eq!(history.items[0].path, PathBuf::from("f2004.mp4"));
    }

    #[test]
    fn search_and_labels() {
        let it = item("dir/Bai Hat.mp3", "Bài Hát Hay");
        assert!(it.matches("  hát "));
        assert!(it.matches("bai hat"));
        assert!(!it.matches("phim"));
        assert_eq!(it.format_label(), "MP3");
        assert_eq!(age_label(100, 90), "vừa xong");
        assert_eq!(age_label(1000, 100), "15 phút trước");
        assert_eq!(age_label(7300, 100), "2 giờ trước");
        assert_eq!(age_label(200_000, 100), "2 ngày trước");
    }
}
